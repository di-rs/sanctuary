"""A saved box has one owner, a reserved size and at most one run at a time."""

import asyncio
import os
import subprocess
import threading
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from pathlib import Path
from uuid import UUID, uuid4

import httpx
import pytest
from boxie.api.app import ApiConfig, create_app
from boxie.application.admission import BoxPolicy
from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import EnsureRequest, SupervisorObservation
from boxie.domain.models import Principal, SandboxSpec, SandboxState, SupervisorIdentity
from boxie.persistence.boxes import BoxRecords, PostgresBoxes
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import Box
from boxie.persistence.postgres import PostgresLifecycle
from boxie.persistence.start_guard import PostgresStartGuard
from boxie.sandbox.execution import boxes as execution_boxes
from boxie.sandbox.execution.boxes import BoxWorkspaces
from boxie.sandbox.workspace import copy_image, create_image
from boxie_test_support.api import CONSUMER_AUTH, FOREIGN_AUTH, artifact, serve
from database_support import OWNER, database, upload
from sqlalchemy import update
from sqlmodel import col

pytestmark = pytest.mark.integration

MEBIBYTE = 1024 * 1024
SIZE = 16 * MEBIBYTE
KEY = {"Idempotency-Key": "first"}


@asynccontextmanager
async def installation(
    dsn: str, root: Path, policy: BoxPolicy | None = None
) -> AsyncIterator[
    tuple[PostgresLifecycle, PostgresBoxes, SessionFactory, SandboxSpec, httpx.AsyncClient]
]:
    async with database(dsn, root) as (life, artifacts, sessions, _):
        boxes = PostgresBoxes(sessions, policy)
        app = create_app(
            ApiConfig(
                release="test",
                consumers={"one": b"consumer-one-secret", "two": b"consumer-two-secret"},
            ),
            life,
            artifacts,
            None,  # type: ignore[arg-type]
            jobs=life,
            boxes=boxes,
        )
        async with (
            serve(app) as url,
            httpx.AsyncClient(base_url=url, headers=CONSUMER_AUTH) as client,
        ):
            yield life, boxes, sessions, await upload(artifacts), client


async def remove(life: PostgresLifecycle, identifier: UUID, boot: UUID) -> None:
    assert await life.record_observation(
        SupervisorObservation(
            identifier,
            OWNER,
            life.identity,
            1,
            boot,
            1,
            datetime.now(UTC),
            SandboxState.TERMINATED,
            False,
            True,
        )
    )


def test_box_api_ownership_retries_and_validation(tmp_path: Path, postgres_dsn: str) -> None:
    async def exercise() -> None:
        async with installation(postgres_dsn, tmp_path) as (_, _, _, _, client):
            body = {"workspace_bytes": SIZE}
            replies = await asyncio.gather(
                *(client.post("/v1/boxes", json=body, headers=KEY) for _ in range(4))
            )
            assert sorted(reply.status_code for reply in replies) == [200, 200, 200, 201]
            [box] = {reply.json()["id"] for reply in replies}
            route = f"/v1/boxes/{box}"
            view = (await client.get(route)).json()
            assert (view["workspace_bytes"], view["run_id"]) == (SIZE, None)
            assert (await client.get("/v1/boxes")).json() == {"boxes": [view]}
            changed = await client.post(
                "/v1/boxes", json={"workspace_bytes": SIZE + 4096}, headers=KEY
            )
            assert changed.status_code == 409
            for invalid in (SIZE - 4096, SIZE + 1, 2**40, "16M"):
                reply = await client.post(
                    "/v1/boxes", json={"workspace_bytes": invalid}, headers={"Idempotency-Key": "x"}
                )
                assert reply.status_code == 422
            assert (await client.get("/v1/boxes", headers=FOREIGN_AUTH)).json() == {"boxes": []}
            for method in ("GET", "DELETE"):
                reply = await client.request(method, route, headers=FOREIGN_AUTH)
                assert reply.status_code == 404
            foreign = {"artifact_id": await artifact(client), "box_id": str(uuid4())}
            reply = await client.post("/v1/sandboxes", json=foreign, headers=KEY)
            assert (reply.status_code, reply.json()["detail"]) == (404, "box not found")
            assert (await client.delete(route)).status_code == 204
            assert (await client.delete(route)).status_code == 204
            assert (await client.get(route)).status_code == 404
            assert (await client.post("/v1/boxes", json=body, headers=KEY)).status_code == 410

    asyncio.run(exercise())


def test_one_run_holds_a_box_until_its_container_is_gone(tmp_path: Path, postgres_dsn: str) -> None:
    async def exercise() -> None:
        async with installation(postgres_dsn, tmp_path) as (life, boxes, sessions, plain, _):
            box, _ = await boxes.create(OWNER, "box", SIZE)
            spec = replace(plain, box_id=box.id)
            foreign, _ = await boxes.create(Principal("two"), "box", SIZE)
            with pytest.raises(BoxieError, match="box not found"):
                await life.submit(OWNER, "foreign", replace(plain, box_id=foreign.id))
            outcomes = await asyncio.gather(
                *(life.submit(OWNER, f"run-{number}", spec) for number in range(4)),
                return_exceptions=True,
            )
            [run] = [item for item in outcomes if not isinstance(item, BaseException)]
            refused = [item for item in outcomes if isinstance(item, BoxieError)]
            assert [error.status for error in refused] == [409] * 3
            assert (await boxes.get(OWNER, box.id)).run_id == run.id
            with pytest.raises(BoxieError, match="in use"):
                await boxes.delete(OWNER, box.id)

            records, boot = BoxRecords(sessions), uuid4()
            reserved, scratch = await records.reserved(OWNER, run.id, box.id)
            assert (reserved.workspace_bytes, scratch) == (SIZE, None)
            with pytest.raises(BoxieError, match="not reserved"):
                await records.reserved(OWNER, uuid4(), box.id)
            assert await life.bind_supervisor_boot(OWNER, life.identity, run.id, 1, None, boot)
            request = EnsureRequest.from_request(await life.load_request(run.id))
            guard = PostgresStartGuard(sessions)
            assert request.spec.box_id == box.id
            assert await guard.initialization(request, boot) == "execute"
            assert await guard.start_allowed(request, boot)
            await records.expire(timedelta(0))
            assert [item.id for item in await records.deleting()] == [foreign.id]

            await remove(life, run.id, boot)
            assert (await boxes.get(OWNER, box.id)).run_id is None
            assert not await guard.start_allowed(request, boot)
            again = await life.submit(OWNER, "again", spec)
            assert again.id != run.id

    asyncio.run(exercise())


def test_box_budgets_count_a_box_until_its_files_are_deleted(
    tmp_path: Path, postgres_dsn: str
) -> None:
    async def exercise() -> None:
        policy = BoxPolicy(
            default_bytes=SIZE, maximum_bytes=SIZE, consumer_bytes=2 * SIZE, total_bytes=3 * SIZE
        )
        async with installation(postgres_dsn, tmp_path, policy) as (_, boxes, sessions, _, _):
            outcomes = await asyncio.gather(
                *(boxes.create(OWNER, str(number), None) for number in range(5)),
                return_exceptions=True,
            )
            created = [item[0] for item in outcomes if not isinstance(item, BaseException)]
            assert len(created) == 2
            await boxes.create(Principal("two"), "one", None)
            with pytest.raises(BoxieError, match="capacity") as refusal:
                await boxes.create(Principal("two"), "two", None)
            assert refusal.value.status == 507
            changed = PostgresBoxes(sessions, BoxPolicy(default_bytes=2 * SIZE))
            assert (await changed.create(Principal("two"), "one", None))[1] is False
            await boxes.delete(OWNER, created[0].id)
            with pytest.raises(BoxieError, match="capacity"):
                await boxes.create(OWNER, "next", None)
            records = BoxRecords(sessions)
            [deleted] = await records.deleting()
            await records.collected(deleted.id)
            await boxes.create(OWNER, "next", None)
            await records.purge(timedelta(days=1))
            with pytest.raises(BoxieError, match="deleted"):
                await boxes.create(OWNER, deleted.idempotency_key, None)

    asyncio.run(exercise())


class Volumes:
    def __init__(self) -> None:
        self.failing = True

    async def delete_volume(self, name: str) -> None:
        if self.failing:
            raise OSError("volume in use")


def test_idle_boxes_are_deleted_only_after_docker_lets_go(
    tmp_path: Path, postgres_dsn: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(
        execution_boxes, "delete_image", lambda image, device: image.unlink(missing_ok=True)
    )
    removed: list[int] = []
    monkeypatch.setattr(execution_boxes, "remove_device", removed.append)

    async def exercise() -> None:
        async with installation(postgres_dsn, tmp_path) as (life, boxes, sessions, plain, _):
            idle, _ = await boxes.create(OWNER, "idle", SIZE)
            recent, _ = await boxes.create(OWNER, "recent", SIZE)
            async with sessions.begin() as session:
                await session.exec(
                    update(Box)
                    .where(col(Box.id) == idle.id)
                    .values(last_used_at=datetime.now(UTC) - timedelta(days=31))
                )
            root, volumes = tmp_path / "boxes", Volumes()
            root.mkdir()
            image = root / f"{idle.id}.img"
            image.touch()
            workspaces = BoxWorkspaces(
                BoxRecords(sessions),
                volumes,
                root,
                SupervisorIdentity(uuid4(), "host"),
                timedelta(days=30),
            )
            await workspaces.collect()
            assert image.exists() and len(await workspaces.records.deleting()) == 1
            volumes.failing = False
            await workspaces.collect()
            assert not image.exists() and await workspaces.records.deleting() == []
            assert [box.id for box in await boxes.owned(OWNER)] == [recent.id]
            assert removed == []
            await workspaces.records.initialized(recent.id)
            await workspaces.collect()
            async with sessions() as session:
                stored = await session.get(Box, recent.id)
            assert stored is not None and removed == [stored.device]
            await life.submit(OWNER, "run", replace(plain, box_id=recent.id))
            await workspaces.collect()
            assert removed == [stored.device]

    asyncio.run(exercise())


def test_a_cancelled_run_leaves_no_image_after_its_box_is_deleted(
    tmp_path: Path, postgres_dsn: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    entered, release = threading.Event(), threading.Event()

    def slow(image: Path, _size: int) -> None:
        entered.set()
        release.wait(10)
        image.touch()

    monkeypatch.setattr(execution_boxes, "create_image", slow)
    monkeypatch.setattr(
        execution_boxes, "delete_image", lambda image, device: image.unlink(missing_ok=True)
    )

    async def exercise() -> None:
        async with installation(postgres_dsn, tmp_path) as (life, boxes, sessions, plain, _):
            root, volumes = tmp_path / "boxes", Volumes()
            root.mkdir()
            volumes.failing = False
            workspaces = BoxWorkspaces(
                BoxRecords(sessions), volumes, root, life.identity, timedelta(days=30)
            )
            runs, boot = [], uuid4()
            for key in ("writing", "waiting"):
                box, _ = await boxes.create(OWNER, key, SIZE)
                run = await life.submit(OWNER, f"run-{key}", replace(plain, box_id=box.id))
                await life.bind_supervisor_boot(OWNER, life.identity, run.id, 1, None, boot)
                request = EnsureRequest.from_request(await life.load_request(run.id))
                runs.append((box, run, request))

            async def attach(request: EnsureRequest) -> None:
                async with workspaces.attached(request):
                    raise AssertionError("attached an abandoned run")

            attempts = [asyncio.create_task(attach(request)) for _, _, request in runs]
            await asyncio.to_thread(entered.wait, 10)
            await asyncio.sleep(0.1)
            for attempt in attempts:
                attempt.cancel()
            await asyncio.gather(*attempts, return_exceptions=True)
            for box, run, _ in runs:
                await remove(life, run.id, boot)
                await boxes.delete(OWNER, box.id)
            collecting = asyncio.create_task(workspaces.collect())
            await asyncio.sleep(0.1)
            assert not collecting.done()
            release.set()
            await collecting
            assert await workspaces.records.deleting() == []
            await asyncio.gather(*workspaces._preparing, return_exceptions=True)
            assert list(root.iterdir()) == []

    asyncio.run(exercise())


def test_a_dry_run_works_on_a_counted_copy_that_is_deleted_after_it(
    tmp_path: Path, postgres_dsn: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    attached: list[tuple[str, int]] = []

    def attach(image: Path, device: int) -> int:
        attached.append((image.name, device))
        return os.open(image, os.O_RDONLY)

    monkeypatch.setattr(execution_boxes, "attach_image", attach)
    monkeypatch.setattr(
        execution_boxes, "create_image", lambda image, size: image.write_bytes(b"saved")
    )
    monkeypatch.setattr(
        execution_boxes, "delete_image", lambda image, device: image.unlink(missing_ok=True)
    )
    monkeypatch.setattr(execution_boxes, "remove_device", lambda device: None)

    async def exercise() -> None:
        async with installation(postgres_dsn, tmp_path) as (life, boxes, sessions, plain, client):
            body = {"artifact_id": str(plain.artifact_id), "profile_id": "shell"}
            body |= {"command": ["/bin/sh"], "dry_run": True}  # type: ignore[dict-item]
            reply = await client.post("/v1/jobs", json=body, headers=KEY)
            assert reply.status_code == 422

            box, _ = await boxes.create(OWNER, "box", SIZE)
            spec = replace(plain, box_id=box.id, is_job=True, dry_run=True)
            life.box_policy = BoxPolicy(
                default_bytes=SIZE, maximum_bytes=SIZE, total_bytes=2 * SIZE - 1
            )
            with pytest.raises(BoxieError, match="capacity") as refusal:
                await life.submit_job(OWNER, "run", spec)
            assert refusal.value.status == 507
            life.box_policy = BoxPolicy(
                default_bytes=SIZE, maximum_bytes=SIZE, total_bytes=2 * SIZE
            )
            run = await life.submit_job(OWNER, "run", spec)
            with pytest.raises(BoxieError, match="capacity"):
                await PostgresBoxes(sessions, life.box_policy).create(OWNER, "other", SIZE)
            boot = uuid4()
            await life.bind_supervisor_boot(OWNER, life.identity, run.id, 1, None, boot)
            request = EnsureRequest.from_request(await life.load_request(run.id))
            assert request.spec.dry_run

            root, volumes = tmp_path / "boxes", Volumes()
            root.mkdir()
            volumes.failing = False
            workspaces = BoxWorkspaces(
                BoxRecords(sessions), volumes, root, life.identity, timedelta(days=30)
            )
            async with workspaces.attached(request) as mounts:
                assert [(mount["Target"], mount["ReadOnly"]) for mount in mounts] == [
                    ("/.boxie-original", True),
                    ("/workspace", False),
                ]
                assert len({mount["Source"] for mount in mounts}) == 2
            [original, copy] = attached
            assert original[0] == f"{box.id}.img" and original[1] != copy[1]
            (root / copy[0]).write_bytes(b"changed by the run")
            async with workspaces.attached(request):
                assert (root / copy[0]).read_bytes() == b"changed by the run"
            assert (root / original[0]).read_bytes() == b"saved"

            await workspaces.collect()
            assert (root / copy[0]).exists()
            await remove(life, run.id, boot)
            volumes.failing = True
            await workspaces.collect()
            with pytest.raises(BoxieError, match="capacity"):
                await life.submit_job(OWNER, "again", spec)
            volumes.failing = False
            await workspaces.collect()
            assert [path.name for path in root.glob("*.img")] == [original[0]]
            await PostgresBoxes(sessions, life.box_policy).create(OWNER, "other", SIZE)

    asyncio.run(exercise())


def test_a_copied_workspace_keeps_its_contents_and_reserves_its_size(tmp_path: Path) -> None:
    source, target = tmp_path / "source.img", tmp_path / "target.img"
    with source.open("wb") as file:
        file.write(b"start")
        file.seek(SIZE // 2)
        file.write(b"middle")
        file.truncate(SIZE)
    copy_image(source, target)
    assert target.read_bytes() == source.read_bytes()
    assert target.stat().st_blocks * 512 >= SIZE
    target.write_bytes(b"used")
    copy_image(source, target)
    assert target.read_bytes() == b"used"
    assert sorted(tmp_path.iterdir()) == [source, target]


def test_a_new_workspace_is_empty_private_and_fully_reserved(tmp_path: Path) -> None:
    image = tmp_path / "boxes" / "one.img"
    create_image(image, SIZE)
    info = image.stat()
    assert info.st_size == SIZE and info.st_blocks * 512 >= SIZE

    def inspect(command: str) -> str:
        return subprocess.run(
            ["debugfs", "-R", command, str(image)], check=True, capture_output=True, text=True
        ).stdout

    root = inspect("stat <2>")
    assert "Mode:  0700" in root and "User: 65534   Group: 65534" in root
    assert "lost+found" not in inspect("ls <2>")
    assert list(image.parent.iterdir()) == [image]
