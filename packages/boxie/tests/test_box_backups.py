"""Boxes come back from their copies on a host that has nothing else left."""

import asyncio
import os
import shutil
import subprocess
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import dataclass, replace
from datetime import UTC, datetime, timedelta
from pathlib import Path
from uuid import UUID, uuid4

import pytest
from boxie.backup import boxes as module
from boxie.backup.boxes import BoxBackups
from boxie.backup.restic import Restic, ResticError
from boxie.contracts.boxes import BoxView
from boxie.domain.models import Principal, SandboxSpec
from boxie.persistence.box_backups import BoxBackupRecords
from boxie.persistence.boxes import BoxRecords, PostgresBoxes
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import Box
from boxie.persistence.postgres import PostgresLifecycle
from boxie.sandbox.workspace import copy_image, create_image
from database_support import OWNER, database, upload
from sqlalchemy import delete, func, update
from sqlmodel import col

pytestmark = pytest.mark.integration

SIZE = 16 * 1024 * 1024


@dataclass
class Host:
    boxes: PostgresBoxes
    sessions: SessionFactory
    data: Path
    backups: BoxBackups
    life: PostgresLifecycle
    spec: SandboxSpec

    def image(self, box: UUID) -> Path:
        return self.data / "boxes" / f"{box}.img"

    async def used(self, box: UUID) -> None:
        async with self.sessions.begin() as session:
            await session.exec(
                update(Box).where(col(Box.id) == box).values(last_used_at=func.clock_timestamp())
            )

    async def box(self, key: str, owner: Principal = OWNER) -> UUID:
        view, _ = await self.boxes.create(owner, key, SIZE)
        await asyncio.to_thread(create_image, self.image(view.id), SIZE)
        await BoxRecords(self.sessions).initialized(view.id)
        return view.id

    def write(self, box: UUID, content: str) -> None:
        source = self.data / "content"
        source.write_text(content)
        for command in ("rm note", f"write {source} note"):
            subprocess.run(
                ["debugfs", "-w", "-R", command, str(self.image(box))],
                check=True,
                capture_output=True,
            )

    def read(self, box: UUID) -> str:
        command = ["debugfs", "-R", "cat note", str(self.image(box))]
        return subprocess.run(command, check=True, capture_output=True, text=True).stdout

    def check(self, box: UUID) -> None:
        subprocess.run(["e2fsck", "-fn", str(self.image(box))], check=True, capture_output=True)

    async def restore(self, *wanted: UUID) -> dict[UUID, str]:
        report: dict[UUID, str] = {}
        await self.backups.restore(list(wanted), report.__setitem__)
        return report

    async def lose(self, *, database: bool) -> None:
        shutil.rmtree(self.data)
        self.data.mkdir()
        if database:
            async with self.sessions.begin() as session:
                await session.exec(delete(Box))


@asynccontextmanager
async def host(dsn: str, root: Path) -> AsyncIterator[Host]:
    if shutil.which("restic") is None:
        pytest.fail("install restic to run these tests")
    password = root / "password"
    password.write_text("a password kept elsewhere")
    async with database(dsn, root) as (life, artifacts, sessions, _):
        data = root / "data"
        data.mkdir()
        restic = Restic(str(root / "repository"), password, root / "cache")
        await restic.prepare()
        yield Host(
            PostgresBoxes(sessions),
            sessions,
            data,
            BoxBackups(BoxBackupRecords(sessions), restic, data),
            life,
            await upload(artifacts),
        )


def current(view: BoxView) -> bool:
    return view.backed_up_at is not None and view.backed_up_at >= view.last_used_at


@pytest.mark.parametrize("database_lost", [False, True])
def test_a_lost_host_gets_its_boxes_back(
    postgres_dsn: str, tmp_path: Path, database_lost: bool
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            first = await subject.box("first, with a comma")
            second = await subject.box("second", Principal("two"))
            unsaved: set[UUID] = set()
            subject.write(first, "one")
            subject.write(second, "two")
            assert not current(await subject.boxes.get(OWNER, first))
            await subject.backups.back_up()
            assert current(await subject.boxes.get(OWNER, first))
            subject.write(first, "changed")
            await subject.used(first)
            assert not current(await subject.boxes.get(OWNER, first))
            await subject.backups.back_up()
            safe = (await subject.boxes.get(OWNER, first)).last_used_at
            before = await subject.boxes.get(OWNER, first)
            subject.write(first, "never copied")
            await subject.used(first)

            if not database_lost:
                unsaved.add(await subject.box("never copied"))
            await subject.lose(database=database_lost)
            report = await subject.restore()
            assert {box for box in report if report[box] == "failed, it has no copy"} == unsaved
            report = {box: result for box, result in report.items() if box not in unsaved}
            assert set(report) == {first, second}
            assert all(result.startswith("restored as of") for result in report.values())
            assert (subject.read(first), subject.read(second)) == ("changed", "two")
            image = subject.image(first).stat()
            assert image.st_blocks * 512 >= SIZE and image.st_mode & 0o777 == 0o600
            subject.check(first)
            view = await subject.boxes.get(OWNER, first)
            assert view.restored_from == safe and current(view)
            assert (view.workspace_bytes, view.created_at) == (SIZE, before.created_at)
            again, created = await subject.boxes.create(OWNER, "first, with a comma", SIZE)
            assert (again.id, created) == (first, False)
            assert (await subject.boxes.get(Principal("two"), second)).id == second
            assert await subject.restore(first, second) == dict.fromkeys(
                (first, second), "kept, its files are on this host"
            )
            assert {box.id for box in await subject.backups.records.due()} == {
                first,
                second,
                *unsaved,
            }
            assert (await subject.boxes.get(OWNER, first)).restored_from == safe
            assert os.listdir(subject.data / "box-backups") == []

    asyncio.run(exercise())


@pytest.mark.parametrize("database_lost", [False, True])
@pytest.mark.parametrize("step", ["restored", "_publish"])
def test_an_interrupted_restore_can_be_repeated(
    postgres_dsn: str,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    database_lost: bool,
    step: str,
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            subject.write(box, "kept")
            await subject.backups.back_up()
            await subject.lose(database=database_lost)

            def crash(*_: object) -> None:
                raise OSError("stopped")

            owner = subject.backups.records if step == "restored" else subject.backups
            with monkeypatch.context() as patch:
                patch.setattr(owner, step, crash)
                assert await subject.restore() == {box: "failed, stopped"}
            assert not subject.image(box).exists()
            assert (await subject.restore())[box].startswith("restored")
            assert subject.read(box) == "kept"
            view = await subject.boxes.get(OWNER, box)
            assert view.restored_from is not None and current(view)

    asyncio.run(exercise())


@pytest.mark.parametrize("record", ["missing", "unused", "backed up"])
def test_files_that_survived_the_database_are_kept_and_copied_again(
    postgres_dsn: str, tmp_path: Path, record: str
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            subject.write(box, "copied")
            await subject.backups.back_up()
            subject.write(box, "newer")
            async with subject.sessions.begin() as session:
                if record == "missing":
                    await session.exec(delete(Box))
                elif record == "unused":
                    await session.exec(update(Box).values(initialized=False, backed_up_at=None))
            assert await subject.restore() == {box: "kept, its files are on this host"}
            assert subject.read(box) == "newer"
            view = await subject.boxes.get(OWNER, box)
            assert view.restored_from is None and not current(view)
            assert await subject.backups.records.used() == [box]
            await subject.backups.back_up()
            await subject.lose(database=False)
            await subject.restore()
            assert subject.read(box) == "newer"

    asyncio.run(exercise())


def test_surviving_files_without_a_copy_are_kept_or_reported(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            unused, unknown, deleted = [await subject.box(key) for key in "abc"]
            subject.write(unused, "written after the database backup")
            await subject.boxes.delete(OWNER, deleted)
            async with subject.sessions.begin() as session:
                await session.exec(
                    update(Box).where(col(Box.id) == unused).values(initialized=False)
                )
                await session.exec(delete(Box).where(col(Box.id) == unknown))
            assert await subject.restore() == {
                unused: "kept, its files are on this host",
                unknown: "failed, neither the database nor a copy says whose files these are",
            }
            assert await subject.backups.records.used() == [unused]
            assert [box.id for box in await subject.backups.records.due()] == [unused]
            assert subject.read(unused) == "written after the database backup"

    asyncio.run(exercise())


def test_a_copy_that_was_never_recorded_is_still_deleted(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")

            async def crash(_: Box) -> None:
                raise OSError("stopped")

            with monkeypatch.context() as patch:
                patch.setattr(subject.backups.records, "backed_up", crash)
                await subject.backups.back_up()
            assert set(await subject.backups.restic.latest()) == {box}
            records = BoxRecords(subject.sessions)
            await subject.boxes.delete(OWNER, box)
            await records.collected(box)
            await records.purge(timedelta(0))
            assert await subject.backups.records.forgotten() == [box]
            await subject.backups.back_up()
            assert await subject.backups.restic.latest() == {}
            await records.purge(timedelta(0))
            async with subject.sessions() as session:
                assert await session.get(Box, box) is None

    asyncio.run(exercise())


def test_a_box_in_use_when_its_host_was_lost_is_restored(postgres_dsn: str, tmp_path: Path) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            subject.write(box, "kept")
            await subject.backups.back_up()
            run = await subject.life.submit(OWNER, "run", replace(subject.spec, box_id=box))
            await subject.lose(database=False)
            assert (await subject.restore())[box].startswith("restored")
            assert subject.read(box) == "kept"
            assert (await subject.boxes.get(OWNER, box)).run_id == run.id

    asyncio.run(exercise())


def test_a_run_that_starts_during_the_copy_postpones_the_backup(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            loop, copy = asyncio.get_running_loop(), copy_image

            def interrupted(source: Path, target: Path, *, reserve: bool) -> None:
                copy(source, target, reserve=reserve)
                asyncio.run_coroutine_threadsafe(subject.used(box), loop).result(10)

            with monkeypatch.context() as patch:
                patch.setattr(module, "copy_image", interrupted)
                await subject.backups.back_up()
            assert await subject.backups.restic.latest() == {}
            assert not current(await subject.boxes.get(OWNER, box))
            await subject.backups.back_up()
            assert current(await subject.boxes.get(OWNER, box))

    asyncio.run(exercise())


def test_a_deleted_box_loses_its_copies(postgres_dsn: str, tmp_path: Path) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            recorded, unrecorded, kept = [await subject.box(key) for key in "abc"]
            await subject.backups.back_up()
            records = BoxRecords(subject.sessions)
            for box in (recorded, unrecorded):
                await subject.boxes.delete(OWNER, box)
                await records.collected(box)
            await subject.backups.records.dropped(unrecorded)
            async with subject.sessions.begin() as session:
                await session.exec(
                    update(Box)
                    .where(col(Box.id) == recorded)
                    .values(collected_at=datetime.now(UTC) - timedelta(days=30))
                )
            await records.purge(timedelta(days=7))
            assert await subject.backups.records.forgotten() == [recorded]
            await subject.backups.back_up()
            assert set(await subject.backups.restic.latest()) == {unrecorded, kept}
            assert (await subject.restore(unrecorded))[unrecorded] == "skipped, it was deleted"
            subject.backups._prune_at = 0
            await subject.backups.back_up()
            assert set(await subject.backups.restic.latest()) == {kept}
            await records.purge(timedelta(days=7))
            assert await subject.backups.records.forgotten() == []

            # A new database knows none of the boxes, and must not erase their copies.
            await subject.lose(database=True)
            subject.backups._prune_at = 0
            await subject.backups.back_up()
            assert set(await subject.backups.restic.latest()) == {kept}

    asyncio.run(exercise())


def test_unavailable_storage_is_reported_once_and_retried(
    postgres_dsn: str,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    caplog: pytest.LogCaptureFixture,
) -> None:
    monkeypatch.setattr(module, "RETRY_SECONDS", 0.01)
    monkeypatch.setattr(module, "POLL_SECONDS", 0.01)

    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box, missing = await subject.box("box"), await subject.box("missing")
            subject.image(missing).unlink()
            password = tmp_path / "password"
            right = password.read_text()
            password.write_text("another password")
            with pytest.raises(ResticError, match=r"^restic snapshots failed .*wrong password"):
                await subject.backups.restic.latest()
            task = asyncio.create_task(subject.backups.run())
            async with asyncio.timeout(20):
                while not caplog.messages:
                    await asyncio.sleep(0.05)
            await asyncio.sleep(2)
            assert not task.done() and len(caplog.messages) == 1
            assert "wrong password" in caplog.messages[0]
            password.write_text(right)
            async with asyncio.timeout(20):
                while not current(await subject.boxes.get(OWNER, box)):
                    await asyncio.sleep(0.05)
            await asyncio.sleep(0.5)
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)
            assert caplog.messages[1:] == [f"box backup failed; retry pending: {missing}"]
            assert (await subject.restore(unknown := uuid4()))[unknown] == "failed, it has no copy"

    asyncio.run(exercise())
