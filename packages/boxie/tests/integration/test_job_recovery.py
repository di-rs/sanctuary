"""A new private client rejoins a job after SIGKILL at a chosen execution boundary."""

import asyncio
import base64
import hashlib
import io
import json
import multiprocessing
import os
import socket
import zipfile
from collections.abc import AsyncIterator
from contextlib import AsyncExitStack, asynccontextmanager, nullcontext
from datetime import UTC, datetime, timedelta
from multiprocessing.process import BaseProcess
from pathlib import Path
from uuid import UUID

import httpx
import pytest
from boxie.api.app import ApiConfig, create_app
from boxie.application.admission import JobPolicy
from boxie.bootstrap.config import SupervisorConfig
from boxie.domain.models import LifetimePolicy
from boxie.persistence.database import database
from boxie.persistence.migrate import migrate
from boxie.persistence.models import JobResult, Outbox, Sandbox
from boxie.persistence.outbox import PostgresOutbox
from boxie.persistence.postgres import PostgresLifecycle
from boxie.sandbox.transport.client import SupervisorClient
from boxie.temporal.contracts import lifecycle_queue
from boxie.temporal.dispatcher import CommandDelivery
from boxie_test_support.api import CONSUMER_AUTH, FOREIGN_AUTH, artifact, serve
from boxie_test_support.dependencies import POSTGRES_IMAGE, docker
from boxie_test_support.supervisor import configuration
from database_support import counts
from fastapi import FastAPI
from sqlalchemy import func, update
from sqlmodel import col
from temporal_test_server import test_server_path as pinned_server
from temporalio.contrib.pydantic import pydantic_data_converter
from temporalio.testing import WorkflowEnvironment

from integration.job_supervisor import run_supervisor

pytestmark = pytest.mark.integration


@asynccontextmanager
async def supervisor_process(
    config: SupervisorConfig,
    dsn: str,
    address: str,
    listener: socket.socket,
    root: Path,
    interrupt: str | None,
) -> AsyncIterator[BaseProcess]:
    process = multiprocessing.get_context("spawn").Process(
        target=run_supervisor,
        args=(
            config,
            dsn,
            address,
            listener,
            root,
            interrupt,
            os.environ.get("BOXIE_JOB_TEST_RUNTIME", "runc"),
        ),
    )
    process.start()
    try:
        async with httpx.AsyncClient(
            headers={"Authorization": "Bearer supervisor-test-secret"}
        ) as client:
            async with asyncio.timeout(30):
                while True:
                    assert process.exitcode is None, process.exitcode
                    try:
                        response = await client.get(
                            f"http://127.0.0.1:{listener.getsockname()[1]}/readyz", timeout=0.5
                        )
                        if response.status_code == 200:
                            break
                    except httpx.TransportError:
                        pass
                    await asyncio.sleep(0.05)
        yield process
    finally:
        if process.is_alive():
            process.kill()
        await asyncio.to_thread(process.join, 10)
        assert process.exitcode is not None
        process.close()


@asynccontextmanager
async def job_api(
    config: SupervisorConfig, dsn: str, listener: socket.socket
) -> AsyncIterator[tuple[FastAPI, WorkflowEnvironment, PostgresLifecycle]]:
    async with (
        await WorkflowEnvironment.start_time_skipping(
            test_server_existing_path=str(pinned_server()),
            data_converter=pydantic_data_converter,
        ) as env,
        database(dsn) as sessions,
        SupervisorClient(
            f"http://127.0.0.1:{listener.getsockname()[1]}", b"supervisor-test-secret"
        ) as control,
    ):
        life = PostgresLifecycle(
            sessions,
            control,
            config.identity,
            control.ready,
            job_policy=JobPolicy(profile_grants={"one": frozenset({"batch"})}),
        )
        delivery = CommandDelivery(
            PostgresOutbox(sessions, config.identity),
            env.client,
            lifecycle_queue(config.identity),
        )
        app = create_app(
            ApiConfig(
                release="test",
                consumers={"one": b"consumer-one-secret", "two": b"consumer-two-secret"},
            ),
            life,
            control,
            control,
            jobs=life,
            deliver=delivery.deliver_pending,
        )
        yield app, env, life


async def wait_for_cleanup(
    client: httpx.AsyncClient, route: str, life: PostgresLifecycle, expected: str
) -> None:
    try:
        async with asyncio.timeout(95):
            while (await counts(life.sessions))[1:3] != (0, 0):
                await asyncio.sleep(0.1)
    except TimeoutError:
        status = await client.get(route)
        pytest.fail(f"capacity and artifact still reserved, job status {status.text}")
    status = await client.get(route)
    assert status.status_code == 200 and status.json()["state"] == expected


async def wait_for_provision_ack(env: WorkflowEnvironment, identifier: UUID) -> None:
    handle = env.client.get_workflow_handle(f"boxie/sandbox/{identifier}")
    async with asyncio.timeout(20):
        while True:
            scheduled = None
            completed = False
            for event in (await handle.fetch_history()).events:
                activity = event.activity_task_scheduled_event_attributes
                if activity.activity_type.name == "ensure_sandbox":
                    scheduled = event.event_id
                if event.activity_task_completed_event_attributes.scheduled_event_id == scheduled:
                    completed = True
                if completed and event.HasField("timer_started_event_attributes"):
                    return
            await asyncio.sleep(0.1)


def assert_result(result: httpx.Response, state: str, exit_code: int, truncated: bool) -> None:
    if state == "outcome_unknown":
        assert result.status_code == 409
        return
    assert result.status_code == 200
    payload = result.json()
    assert payload["exit_code"] == exit_code
    assert base64.b64decode(payload["stdout_base64"]) == (
        b"out\xffEXT" if truncated else b"out\xff"
    )
    assert base64.b64decode(payload["stderr_base64"]) == (b"" if truncated else b"err")
    assert payload["truncated"] is truncated


async def assert_expired_receipt(
    life: PostgresLifecycle,
    client: httpx.AsyncClient,
    identifier: UUID,
    body: dict[str, object],
    key: dict[str, str],
) -> None:
    expired = func.clock_timestamp() - timedelta(days=8)
    route = f"/v1/jobs/{identifier}"
    async with life.sessions.begin() as session:
        await session.exec(
            update(Sandbox).where(col(Sandbox.id) == identifier).values(cleaned_at=expired)
        )
    assert (await client.get(route + "/result")).status_code == 410
    await life.purge_retained()
    async with life.sessions.begin() as session:
        assert await session.get(JobResult, identifier) is None
        assert await session.get(Sandbox, identifier) is not None
        await session.exec(
            update(Outbox).where(col(Outbox.sandbox_id) == identifier).values(delivered_at=expired)
        )
    assert await life.purge_retained() == 1
    assert (await client.post("/v1/jobs", json=body, headers=key)).json() == {
        "id": str(identifier),
        "state": "failed",
    }
    cancelled = await client.delete(route)
    assert cancelled.status_code == 200 and cancelled.json() == {
        "id": str(identifier),
        "state": "failed",
        "cleanup_pending": False,
    }
    assert (await counts(life.sessions)) == (0, 0, 0, 0)


@pytest.mark.parametrize(
    ("boundary", "expected", "effects"),
    [
        ("before_authorization", "succeeded", 1),
        ("graceful_shutdown", "succeeded", 1),
        ("cut_log", "outcome_unknown", 1),
        ("before_start_journal", "outcome_unknown", 0),
        ("after_authorization", "outcome_unknown", 0),
        ("after_effect", "succeeded", 1),
        ("after_result", "failed", 1),
        ("cancel_running", "outcome_unknown", 1),
        ("kill_running", "succeeded", 1),
        ("stop_running", "succeeded", 1),
        ("past_deadline", "succeeded", 1),
    ],
)
def test_private_job_recovery(
    postgres_dsn: str, tmp_path: Path, boundary: str, expected: str, effects: int
) -> None:
    migrate(postgres_dsn)
    policy = LifetimePolicy(
        max_seconds=40 if boundary == "past_deadline" else 900,
        idle_seconds=30,
        disconnect_seconds=30,
    )
    config = configuration(tmp_path, policy_maximum=policy)
    replacement = config.model_copy(
        update={
            "policy_maximum": LifetimePolicy(
                max_seconds=450, idle_seconds=150, disconnect_seconds=30
            )
        }
    )
    counter = tmp_path / "counter"
    counter.mkdir()
    counter.chmod(0o777)
    installation_filter = f"label=boxie.installation={config.identity.installation_id}"
    exit_code = 7 if boundary == "after_result" else 0
    output = (
        "printf 'out\\377EXTRA'"
        if boundary == "before_authorization"
        else "printf 'out\\377'; printf 'err' >&2"
    )
    running = boundary in ("kill_running", "stop_running", "past_deadline")
    if running:
        output = f'/bin/sleep 8; {output}; printf saved > "$BOXIE_OUTPUT/file"'
    finish = "exec /bin/sleep 600" if boundary == "cancel_running" else f"exit {exit_code}"
    command = ["/bin/sh", "-c", f"printf 'effect\\n' >> /evidence/effects; {output}; {finish}"]
    if boundary == "before_authorization":
        # Extra shell arguments are inert, but must survive both authenticated HTTP hops.
        command.extend(["é" * 2048] * 15 + [""])
        body_size = len(
            httpx.Request(
                "POST",
                "/v1/jobs",
                json={"artifact_id": str(UUID(int=0)), "profile_id": "batch", "command": command},
            ).content
        )
        command[-1] = "x" * (65536 - body_size)
    config.profiles_file.write_text(
        json.dumps(
            {
                "batch": {
                    "image_digest": docker(
                        "image", "inspect", "--format", "{{.Id}}", POSTGRES_IMAGE
                    ),
                    "commands": [command, ["/bin/true"]],
                    "limits": {"output_bytes": 512 if running else 7},
                }
            }
        )
    )

    async def exercise(listener: socket.socket) -> None:
        key = {"Idempotency-Key": "one-operation"}
        async with (
            job_api(config, postgres_dsn, listener) as (app, env, life),
            AsyncExitStack() as api,
        ):
            url = await api.enter_async_context(serve(app))
            address = env.client.service_client.config.target_host
            async with (
                supervisor_process(
                    config, postgres_dsn, address, listener, tmp_path, boundary
                ) as original,
                httpx.AsyncClient(base_url=url, headers=CONSUMER_AUTH) as first,
            ):
                body: dict[str, object] = {
                    "artifact_id": await artifact(first),
                    "profile_id": "batch",
                    "command": command,
                }
                rejected = await first.post(
                    "/v1/jobs", json={**body, "command": ["/bin/false"]}, headers=key
                )
                assert rejected.status_code == 422
                submitted = await first.post("/v1/jobs", json=body, headers=key)
                assert submitted.status_code == 202, submitted.text
                if boundary == "before_authorization":
                    assert len(submitted.request.content) == 65536
                identifier = UUID(submitted.json()["id"])
                route = f"/v1/jobs/{identifier}"
                admitted = await life.load_request(identifier)
                assert admitted.spec.policy == policy
                assert admitted.spec.command == admitted.snapshot.command == tuple(command)
                deadline = admitted.accepted_at + timedelta(seconds=policy.max_seconds)
                assert admitted.absolute_deadline == deadline
                if boundary == "cancel_running" or running:
                    await wait_for_provision_ack(env, identifier)
                    async with asyncio.timeout(20):
                        while not (counter / "effects").exists():
                            await asyncio.sleep(0.05)
                    assert docker("ps", "-q", "--filter", installation_filter)
                else:
                    async with asyncio.timeout(35):
                        while not (tmp_path / "barrier").exists():
                            assert original.exitcode is None
                            await asyncio.sleep(0.05)
                    assert (tmp_path / "barrier").read_text() == boundary
                    assert (counter / "effects").exists() == (
                        boundary in ("after_effect", "after_result", "cut_log")
                    )
                if boundary == "cut_log":
                    # Classification must follow the interrupted log before the supervisor exits.
                    await wait_for_cleanup(first, route, life, expected)
                    assert (await first.get(route + "/result")).status_code == 409
                if boundary == "after_effect":
                    # No provisioning activity remains to drive boot handover on redelivery.
                    await wait_for_provision_ack(env, identifier)
                if boundary == "after_result":
                    cancelled = await first.delete(route)
                    assert cancelled.status_code == 200 and cancelled.json() == {
                        "id": str(identifier),
                        "state": "failed",
                        "cleanup_pending": True,
                    }
                    assert_result(await first.get(route + "/result"), expected, exit_code, False)
                if boundary == "graceful_shutdown":
                    # deploy.sh stops the API and supervisor and checks every
                    # installation/host container, including stopped ones, before migration.
                    await api.aclose()
                    original.terminate()
                    await asyncio.to_thread(original.join, 55)
                    assert original.exitcode is not None
                    assert not docker(
                        "ps",
                        "-aq",
                        "--filter",
                        installation_filter,
                        "--filter",
                        f"label=boxie.host={config.identity.host_id}",
                    )
                    assert (await counts(life.sessions))[1:3] == (1, 1)
                if boundary == "stop_running":
                    original.terminate()
                    await asyncio.to_thread(original.join, 55)
                    assert original.exitcode is not None
            if running:
                assert docker("ps", "-q", "--filter", installation_filter)
            if boundary == "past_deadline":
                await asyncio.sleep(max(0, (deadline - datetime.now(UTC)).total_seconds()) + 1)
                assert not docker("ps", "-q", "--filter", installation_filter)
            if boundary == "cancel_running":
                async with httpx.AsyncClient(base_url=url, headers=CONSUMER_AUTH) as stopped:
                    assert (await stopped.delete(route, headers=FOREIGN_AUTH)).status_code == 404
                    for _ in range(2):
                        cancelled = await stopped.delete(route)
                        assert cancelled.status_code == 200 and cancelled.json() == {
                            "id": str(identifier),
                            "state": "running",
                            "cleanup_pending": True,
                        }
                assert (await counts(life.sessions))[1:3] == (1, 1)
                assert docker("ps", "-q", "--filter", installation_filter)
            async with (
                supervisor_process(replacement, postgres_dsn, address, listener, tmp_path, None),
                serve(app) if boundary == "graceful_shutdown" else nullcontext(url) as restored_url,
                httpx.AsyncClient(base_url=restored_url, headers=CONSUMER_AUTH) as fresh,
            ):
                replay = await fresh.post("/v1/jobs", json=body, headers=key)
                assert replay.status_code == 202 and replay.json()["id"] == str(identifier)
                if expected == "outcome_unknown" and boundary != "cancel_running":
                    assert replay.json()["state"] == "outcome_unknown"
                assert (
                    await fresh.post(
                        "/v1/jobs", headers=key, json={**body, "command": ["/bin/true"]}
                    )
                ).status_code == 409
                assert (await fresh.get(route, headers=FOREIGN_AUTH)).status_code == 404
                assert (await fresh.get(route + "/result", headers=FOREIGN_AUTH)).status_code == 404
                assert (await fresh.get(f"/v1/sandboxes/{identifier}")).status_code == 404
                await wait_for_cleanup(fresh, route, life, expected)
                if boundary == "cancel_running":
                    settled = await fresh.delete(route)
                    assert settled.status_code == 200 and settled.json() == {
                        "id": str(identifier),
                        "state": "outcome_unknown",
                        "cleanup_pending": False,
                    }
                    assert not docker("ps", "-aq", "--filter", installation_filter)
                assert_result(
                    await fresh.get(route + "/result"),
                    expected,
                    exit_code,
                    boundary == "before_authorization",
                )
                if running:
                    files = await fresh.get(route + "/files")
                    assert files.headers["content-type"] == "application/zip"
                    assert (
                        files.headers["x-content-sha256"]
                        == hashlib.sha256(files.content).hexdigest()
                    )
                    with zipfile.ZipFile(io.BytesIO(files.content)) as archive:
                        assert archive.read("file") == b"saved"
                    foreign = await fresh.get(route + "/files", headers=FOREIGN_AUTH)
                    assert foreign.status_code == 404
                elif expected != "outcome_unknown":
                    assert (await fresh.get(route + "/files")).status_code == 404
                history = await env.client.get_workflow_handle(
                    f"boxie/sandbox/{identifier}"
                ).fetch_history()
                retried = await life.load_request(identifier)
                assert retried.spec == admitted.spec and retried.absolute_deadline == deadline
                provision_deadlines = []
                for event in history.events:
                    payload = event.SerializeToString()
                    assert all(
                        value not in payload
                        for value in (b"/evidence/effects", b"out\xff", b"b3V0/w==")
                    )
                    activity = event.activity_task_scheduled_event_attributes
                    if activity.activity_type.name == "ensure_sandbox":
                        provision_deadlines.append(
                            event.event_time.ToMilliseconds() / 1000
                            + activity.schedule_to_close_timeout.ToTimedelta().total_seconds()
                        )
                # Temporal can redeliver provisioning throughout the original admission window.
                assert provision_deadlines == [pytest.approx(deadline.timestamp(), abs=2, rel=0)]
                if boundary == "after_result":
                    await assert_expired_receipt(life, fresh, identifier, body, key)
                observed = (
                    (counter / "effects").read_bytes() if (counter / "effects").exists() else b""
                )
                assert observed == b"effect\n" * effects

    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        try:
            asyncio.run(exercise(listener))
        finally:
            # Only this test's randomly generated installation owns these containers.
            ids = docker(
                "ps",
                "-aq",
                "--filter",
                installation_filter,
            ).splitlines()
            if ids:
                docker("rm", "--force", *ids)
