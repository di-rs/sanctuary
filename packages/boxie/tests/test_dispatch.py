"""Committed commands reach a real supervisor through PostgreSQL alone."""

import asyncio
import time
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from pathlib import Path
from uuid import UUID, uuid4

import pytest
from boxie.bootstrap.workers import dispatching
from boxie.dispatch import dispatcher as module
from boxie.dispatch.maintenance import Maintenance
from boxie.domain.lifecycle import SupervisorObservation
from boxie.domain.models import SandboxState, TerminationReason
from boxie.persistence.models import CapacitySlot, Outbox
from boxie.persistence.outbox import OutboxEvent, PostgresOutbox
from boxie_test_support.api import CONSUMER_AUTH, artifact, create, ready, terminal_url
from boxie_test_support.terminal_network import attach
from database_support import OWNER, counts, database, upload
from dispatch_support import lifecycle_stack
from sqlalchemy import func, insert, update
from sqlmodel import col, select
from websockets.asyncio.client import connect

pytestmark = pytest.mark.integration


async def settled(stack: object, expected: tuple[int, int] = (0, 0)) -> None:
    async with asyncio.timeout(20):
        while (await counts(stack.sessions))[1:3] != expected:  # type: ignore[attr-defined]
            await asyncio.sleep(0.02)


def test_a_commit_wakes_the_supervisor_without_polling(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            dispatcher = stack.dispatcher()
            async with dispatching(dispatcher):
                async with asyncio.timeout(5):
                    while not dispatcher.ready:
                        await asyncio.sleep(0.01)
                monkeypatch.setattr(module, "SCAN_SECONDS", 600)
                await asyncio.sleep(5.5)
                uploaded = await artifact(stack.http)
                started = time.monotonic()
                identifier = await create(stack.http, uploaded)
                await ready(stack.http, identifier)
                assert (await stack.http.delete(f"/v1/sandboxes/{identifier}")).status_code == 200
                await settled(stack)
                assert time.monotonic() - started < 60
                assert not await stack.outbox.pending() and not stack.daemon.resources

    asyncio.run(exercise())


@pytest.mark.parametrize("stop_first", [False, True])
def test_commands_survive_lost_notifications_and_acknowledgements(
    postgres_dsn: str, tmp_path: Path, stop_first: bool, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            view = await stack.life.submit(OWNER, "lost-api", await upload(stack.artifacts))
            if stop_first:
                await stack.life.terminate(OWNER, view.id, TerminationReason.REQUESTED)
            stack.daemon.lost_ack = True
            acknowledge, failures = PostgresOutbox.acknowledge, 0

            async def fail_once(store: PostgresOutbox, events: list[OutboxEvent]) -> None:
                nonlocal failures
                failures += 1
                if failures == 1:
                    raise OSError("acknowledgement lost")
                await acknowledge(store, events)

            monkeypatch.setattr(PostgresOutbox, "acknowledge", fail_once)
            async with dispatching(stack.dispatcher(listening=False)):
                async with asyncio.timeout(15):
                    while await stack.outbox.pending(view.id):
                        await asyncio.sleep(0.05)
                assert failures >= 2
                if not stop_first:
                    await ready(stack.http, str(view.id))
                    assert len(stack.daemon.started) == 1
                    await stack.life.terminate(OWNER, view.id, TerminationReason.REQUESTED)
                await settled(stack)
                assert not stack.daemon.resources
                assert stack.daemon.creates == (0 if stop_first else 1)

    asyncio.run(exercise())


def test_an_acknowledged_command_survives_a_supervisor_crash(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            view = await stack.life.submit(OWNER, "acknowledged", await upload(stack.artifacts))
            await stack.outbox.acknowledge(await stack.outbox.pending())
            assert await stack.outbox.unfinished() == [view.id]
            async with dispatching(stack.dispatcher()):
                await ready(stack.http, str(view.id))
                assert stack.daemon.creates == 1

    asyncio.run(exercise())


def test_a_stop_during_docker_create_retains_accounting_until_absence(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            stack.daemon.create_gate = asyncio.Event()
            async with dispatching(stack.dispatcher()):
                identifier = UUID(await create(stack.http, await artifact(stack.http)))
                await asyncio.wait_for(stack.daemon.create_entered.wait(), 5)
                await stack.life.terminate(OWNER, identifier, TerminationReason.REQUESTED)
                await asyncio.sleep(0.5)
                assert (await counts(stack.sessions))[1:3] == (1, 1)
                assert not stack.supervisor.records[identifier].removal_confirmed
                stack.daemon.create_gate.set()
                await settled(stack)
                assert not stack.daemon.started and not stack.daemon.resources

    asyncio.run(exercise())


@pytest.mark.parametrize(
    "cause,requested_first", [("idle", False), ("disconnected", False), ("idle", True)]
)
def test_cleanup_preserves_first_termination_cause(
    postgres_dsn: str, tmp_path: Path, cause: str, requested_first: bool
) -> None:
    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            view = await stack.life.submit(OWNER, "first-cause", await upload(stack.artifacts))
            identity, boot = stack.supervisor.config.identity, stack.supervisor.boot_id
            assert await stack.life.bind_supervisor_boot(OWNER, identity, view.id, 1, None, boot)
            if requested_first:
                await stack.life.terminate(OWNER, view.id, TerminationReason.REQUESTED)
            observation = SupervisorObservation(
                view.id,
                OWNER,
                identity,
                1,
                boot,
                1,
                datetime.now(UTC),
                SandboxState.TERMINATING,
                True,
                cleanup_pending=True,
                reason=TerminationReason(cause),
            )
            assert await stack.life.record_observation(observation)
            assert not await stack.life.record_observation(replace(observation, boot_id=uuid4()))
            async with dispatching(stack.dispatcher()):
                await settled(stack)
                assert (await stack.life.get(OWNER, view.id)).reason == (
                    "requested" if requested_first else cause
                )
                assert not stack.daemon.resources and stack.daemon.creates == 0

    asyncio.run(exercise())


def test_busy_maintenance_preserves_terminal_and_lease(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import json

    monkeypatch.setattr(module, "INSPECT_SECONDS", 1)

    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            gate, busy = asyncio.Event(), asyncio.Event()

            async def held_collect(limit: int = 100) -> int:
                busy.set()
                await gate.wait()
                return 0

            monkeypatch.setattr(stack.artifacts, "collect", held_collect)
            async with dispatching(stack.dispatcher(), stack.artifacts):
                await asyncio.wait_for(busy.wait(), 5)
                identifier = await create(stack.http, await artifact(stack.http))
                await ready(stack.http, identifier)
                record = stack.supervisor.records[UUID(identifier)]
                first_lease = record.control_lease_until
                async with connect(
                    terminal_url(stack.http, identifier), additional_headers=CONSUMER_AUTH
                ) as terminal:
                    epoch, _ = await attach(terminal, order=1)
                    typed = {"type": "input", "epoch": epoch, "source": "user"}
                    await terminal.send(json.dumps({**typed, "data": "responsive"}))
                    assert (await asyncio.wait_for(terminal.recv(), 2))[8:] == b"responsive"
                    async with asyncio.timeout(10):
                        while record.control_lease_until <= first_lease:
                            await asyncio.sleep(0.05)
                    stack.daemon.unreachable = True
                    await stack.http.delete(f"/v1/sandboxes/{identifier}")
                    await asyncio.sleep(3)
                    assert (await counts(stack.sessions))[1:] == (1, 1, 2)
                    stack.daemon.unreachable = False
                    await settled(stack)
                gate.set()

    asyncio.run(exercise())


def test_slots_reserved_beyond_the_capacity_are_reported(postgres_dsn: str, tmp_path: Path) -> None:
    from boxie.application.admission import JobPolicy
    from boxie.domain.errors import BoxieError

    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            spec = await upload(stack.artifacts)
            stack.life.job_policy = JobPolicy(reserved_slots=5)
            stack.life.capacity = 4
            await stack.life.apply_capacity()
            with pytest.raises(BoxieError, match="reserved") as unavailable:
                await stack.life.submit(OWNER, "reserved", spec)
            assert unavailable.value.status == 503
            stack.life.job_policy = JobPolicy(reserved_slots=3)
            await stack.life.submit(OWNER, "last", spec)
            with pytest.raises(BoxieError) as full:
                await stack.life.submit(OWNER, "full", spec)
            assert full.value.status == 429

    asyncio.run(exercise())


def test_capacity_follows_the_setting_and_never_drops_a_slot_in_use(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:

            async def slots() -> list[int]:
                async with stack.sessions() as session:
                    return sorted((await session.exec(select(CapacitySlot.slot))).all())

            assert await slots() == list(range(1, 9))
            stack.life.capacity = 10
            await stack.life.apply_capacity()
            await stack.life.apply_capacity()
            assert await slots() == list(range(1, 11))
            spec = await upload(stack.artifacts)
            views = [await stack.life.submit(OWNER, f"slot-{n}", spec) for n in range(10)]
            stack.life.capacity = 2
            async with dispatching(stack.dispatcher()):
                assert await slots() == list(range(1, 11))
                for view in views:
                    await stack.life.terminate(OWNER, view.id, TerminationReason.REQUESTED)
                await settled(stack)
                assert await slots() == [1, 2]

    asyncio.run(exercise())


@pytest.mark.parametrize("kind", ["artifacts", "artifacts_unavailable", "retention"])
def test_daily_cleanup_drains_more_than_one_batch(
    postgres_dsn: str,
    tmp_path: Path,
    kind: str,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    import os
    import shutil
    import time

    from boxie.persistence.models import Artifact, Sandbox
    from sqlmodel import select

    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            live = await upload(stack.artifacts)
            live_path = await stack.artifacts.path(OWNER, live.artifact_id)
            old = datetime.now(UTC) - timedelta(days=8)
            blocked: Path | None = None
            async with stack.sessions.begin() as session:
                if kind.startswith("artifacts"):
                    for index in range(101):
                        storage = uuid4()
                        (stack.artifacts.root / str(storage)).mkdir()
                        if kind == "artifacts_unavailable" and index == 0:
                            blocked = stack.artifacts.root / str(storage)
                        orphan = stack.artifacts.root / str(uuid4())
                        orphan.mkdir()
                        os.utime(orphan, (time.time() - 7200, time.time() - 7200))
                        session.add(
                            Artifact(
                                id=uuid4(),
                                consumer_id="one",
                                digest="0" * 64,
                                storage_id=storage,
                                retired=True,
                                collection_pending=True,
                                created_at=old + timedelta(seconds=index),
                            )
                        )
                else:
                    for index in range(1001):
                        session.add(
                            Sandbox(
                                id=uuid4(),
                                consumer_id="one",
                                idempotency_key=f"expired-{index}",
                                request_hash="0" * 64,
                                spec={},
                                snapshot={},
                                installation_id=stack.supervisor.config.identity.installation_id,
                                host_id=stack.supervisor.config.identity.host_id,
                                accepted_at=old,
                                absolute_deadline=old + timedelta(hours=1),
                                state="terminated",
                                desired_stop=True,
                                cleaned_at=old,
                            )
                        )
            maintenance = Maintenance(stack.life, stack.supervisor, stack.artifacts)
            remove = shutil.rmtree

            def fail_one(path: Path) -> None:
                if path == blocked:
                    raise OSError("one artifact is unavailable")
                remove(path)

            with monkeypatch.context() as patch:
                patch.setattr(shutil, "rmtree", fail_one)
                if kind.startswith("artifacts"):
                    await maintenance.collect_artifacts()
                else:
                    await maintenance.purge_expired()
            assert live_path.is_dir()
            if kind.startswith("artifacts"):
                assert set(stack.artifacts.root.iterdir()) == {live_path.parent} | (
                    {blocked} if blocked else set()
                )
            else:
                async with stack.sessions() as session:
                    assert (await session.exec(select(Sandbox))).all() == []

    asyncio.run(exercise())


def test_backlog_threshold_preserves_matching_retry_status_and_stop(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        from boxie.domain.errors import BoxieError
        from boxie.domain.models import TerminationReason

        async with database(postgres_dsn, tmp_path) as (life, artifacts, sessions, _config):
            spec = await upload(artifacts)
            first = await life.submit(OWNER, "original", spec)
            async with sessions.begin() as session:
                for index in range(98):
                    await session.exec(
                        insert(Outbox).values(
                            id=uuid4(),
                            deduplication_key=f"readiness-{index}",
                            sandbox_id=first.id,
                            kind="start",
                        )
                    )
            assert await life.ready()  # backlog 99
            await life.submit(OWNER, "at-99", spec)
            assert not await life.ready()  # backlog 100
            with pytest.raises(BoxieError) as unavailable:
                await life.submit(OWNER, "at-100", spec)
            assert unavailable.value.status == 503
            assert (await life.submit(OWNER, "original", spec)).id == first.id
            assert (await life.get(OWNER, first.id)).id == first.id
            assert (
                await life.terminate(OWNER, first.id, TerminationReason.REQUESTED)
            ).cleanup_pending
            async with sessions.begin() as session:
                await session.exec(update(Outbox).values(delivered_at=func.clock_timestamp()))
                await session.exec(
                    update(Outbox)
                    .where(col(Outbox.deduplication_key) == f"{first.id}:start")
                    .values(
                        delivered_at=None, created_at=func.clock_timestamp() - timedelta(seconds=29)
                    )
                )
            assert await life.ready()
            async with sessions.begin() as session:
                await session.exec(
                    update(Outbox)
                    .where(col(Outbox.delivered_at).is_(None))
                    .values(created_at=func.clock_timestamp() - timedelta(seconds=31))
                )
            assert not await life.ready()

    asyncio.run(exercise())


def test_actual_api_process_accepts_status_and_stop_during_supervisor_outage(
    postgres_dsn: str, tmp_path: Path
) -> None:
    import json
    import socket
    import sys

    import httpx
    from boxie.application.admission import JobPolicy
    from boxie.persistence.postgres import PostgresLifecycle

    async def exercise() -> None:
        async with lifecycle_stack(postgres_dsn, tmp_path) as stack:
            spec = await upload(stack.artifacts)
            view = await stack.life.submit(OWNER, "api-outage", spec)
            job_life = PostgresLifecycle(
                stack.sessions,
                stack.life.resolver,
                stack.life.identity,
                stack.life.dependencies,
                job_policy=JobPolicy(profile_grants={"one": frozenset({"shell"})}),
            )
            job = await job_life.submit_job(OWNER, "job-outage", replace(spec, is_job=True))
            dsn_path = tmp_path / "dsn.secret"
            dsn_path.write_text(postgres_dsn)
            dsn_path.chmod(0o600)
            consumer = tmp_path / "consumer.secret"
            consumer.write_text("consumer-one-secret")
            consumer.chmod(0o600)
            with socket.socket() as reservation:
                reservation.bind(("127.0.0.1", 0))
                port = reservation.getsockname()[1]
            configuration = {
                "release": "outage",
                "bind_port": port,
                "identity": {
                    "installation_id": str(stack.supervisor.config.identity.installation_id),
                    "host_id": stack.supervisor.config.identity.host_id,
                },
                "supervisor_url": "http://127.0.0.1:1",
                "supervisor_credential_file": str(stack.supervisor.config.credential_file),
                "consumer_credential_files": {"one": str(consumer)},
                "postgres_dsn_file": str(dsn_path),
            }
            path = tmp_path / "api.json"
            path.write_text(json.dumps(configuration))
            with (tmp_path / "api.log").open("wb") as output:
                process = await asyncio.create_subprocess_exec(
                    sys.executable,
                    "-m",
                    "boxie.bootstrap.api",
                    "--config",
                    str(path),
                    stdout=output,
                    stderr=output,
                )
                try:
                    async with httpx.AsyncClient(
                        base_url=f"http://127.0.0.1:{port}",
                        headers={"Authorization": "Bearer consumer-one-secret"},
                        timeout=10,
                    ) as http:
                        async with asyncio.timeout(10):
                            while True:
                                try:
                                    if (await http.get("/healthz")).status_code == 200:
                                        break
                                except httpx.HTTPError:
                                    pass
                                await asyncio.sleep(0.05)
                        assert (await http.get(f"/v1/sandboxes/{view.id}")).status_code == 200
                        assert (await http.get("/readyz")).status_code == 503
                        assert (await http.delete(f"/v1/sandboxes/{view.id}")).status_code == 200
                        assert (await stack.life.load_request(view.id)).desired_stop
                        route = f"/v1/jobs/{job.id}"
                        for _ in range(2):
                            stopped = await http.delete(route)
                            assert stopped.status_code == 200
                            assert stopped.json() == {
                                "id": str(job.id),
                                "state": "not_started",
                                "cleanup_pending": True,
                            }
                        assert (await job_life.load_request(job.id)).desired_stop
                        assert len(await stack.outbox.pending(job.id)) == 2
                        assert (await counts(stack.sessions))[1:3] == (2, 2)
                finally:
                    process.terminate()
                    await asyncio.wait_for(process.wait(), 5)
            async with dispatching(stack.dispatcher()):
                async with asyncio.timeout(15):
                    while (await counts(stack.sessions))[1:3] != (0, 0):
                        await asyncio.sleep(0.05)
                settled = await job_life.cancel_job(OWNER, job.id)
                assert settled.state == "not_started" and not settled.cleanup_pending
                assert stack.daemon.creates == 0

    asyncio.run(exercise())
