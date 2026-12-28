"""Boxes come back from their copies on a host that has nothing else left."""

import asyncio
import json
import os
import shutil
import subprocess
import sys
from collections.abc import AsyncIterator, Iterator
from contextlib import asynccontextmanager
from dataclasses import dataclass, replace
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any
from uuid import UUID, uuid4

import psycopg
import pytest
from boxie.backup import boxes as module
from boxie.backup.boxes import BoxBackups
from boxie.backup.restic import Restic, ResticError, Snapshot
from boxie.contracts.boxes import BoxView
from boxie.domain.models import Principal, SandboxSpec
from boxie.persistence.box_backups import BoxBackupRecords
from boxie.persistence.boxes import BoxRecords, PostgresBoxes
from boxie.persistence.database import SessionFactory
from boxie.persistence.database import database as session_database
from boxie.persistence.models import Box
from boxie.persistence.postgres import PostgresLifecycle
from boxie.sandbox.workspace import copy_image, create_image
from database_support import OWNER, database, upload
from psycopg import sql
from psycopg.conninfo import conninfo_to_dict, make_conninfo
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
        complete = await self.backups.restore(list(wanted), report.__setitem__)
        assert complete is not any(result.startswith("failed") for result in report.values())
        return report

    async def device(self, box: UUID) -> int:
        async with self.sessions() as session:
            return (await session.get_one(Box, box)).device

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
            BoxBackups(BoxBackupRecords(sessions), restic, data / "boxes"),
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
            device = await subject.device(first)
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
            assert os.listdir(subject.data / "boxes" / ".backup") == []
            assert await subject.device(first) == device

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
            assert [item.id for item in await subject.backups.records.saved()] == [box]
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
            assert [box.id for box in await subject.backups.records.saved()] == [unused]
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
            assert await subject.backups.records.due() == []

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
    caplog.set_level("INFO", logger="boxie.backup.boxes")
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
            attempts, prepare = 0, subject.backups.restic.prepare

            async def counted() -> None:
                nonlocal attempts
                attempts += 1
                await prepare()

            monkeypatch.setattr(subject.backups.restic, "prepare", counted)
            task = asyncio.create_task(subject.backups.run())
            async with asyncio.timeout(20):
                while attempts < 3:
                    await asyncio.sleep(0.05)
            assert not task.done() and len(caplog.messages) == 1
            assert "wrong password" in caplog.messages[0]
            password.write_text(right)
            async with asyncio.timeout(20):
                while "box backups recovered" not in caplog.messages:
                    await asyncio.sleep(0.05)
            assert current(await subject.boxes.get(OWNER, box))
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)
            assert caplog.messages[1:] == [
                f"box backup failed; retry pending: {missing}",
                "box backups recovered",
            ]
            assert (await subject.restore(unknown := uuid4()))[unknown] == "failed, it has no copy"

    asyncio.run(exercise())


def test_a_box_that_is_attached_is_not_copied(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            device = await subject.device(box)
            for answers in ([True], [False, True]):
                pending = iter(answers)

                def attached(number: int, pending: Iterator[bool] = pending) -> bool:
                    assert number == device
                    return next(pending)

                with monkeypatch.context() as patch:
                    patch.setattr(module, "is_attached", attached)
                    await subject.backups.back_up()
                assert await subject.backups.restic.latest() == {}
            await subject.backups.back_up()
            assert current(await subject.boxes.get(OWNER, box))

    asyncio.run(exercise())


def test_old_copies_are_removed_and_their_space_is_freed(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box, restic = await subject.box("box"), subject.backups.restic
            actions: list[str] = []
            run = restic._run

            async def recorded(action: str, *arguments: str, **options: Any) -> bytes:
                actions.append(action)
                return await run(action, *arguments, **options)

            monkeypatch.setattr(restic, "_run", recorded)
            for content in ("one", "two", "three"):
                subject.write(box, content)
                await subject.used(box)
                await subject.backups.back_up()
            # Until seven days have a copy, restic also keeps the first one.
            assert len(json.loads(await run("snapshots", "--json"))) == 2
            assert actions.count("prune") == 1

    asyncio.run(exercise())


def test_a_restore_ignores_a_lock_and_files_left_by_a_killed_process(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box, restic = await subject.box("box"), subject.backups.restic
            subject.write(box, "kept")
            await subject.backups.back_up()
            await subject.lose(database=True)
            left = subject.data / "boxes" / ".backup" / "staged"
            left.mkdir(parents=True)
            lock = tmp_path / "repository" / "locks"
            pruning = await asyncio.create_subprocess_exec(
                "restic", "prune", env=restic.environment, stdout=asyncio.subprocess.DEVNULL
            )
            async with asyncio.timeout(20):
                while not os.listdir(lock):
                    await asyncio.sleep(0.001)
            pruning.kill()
            await pruning.wait()
            assert os.listdir(lock)
            assert (await subject.restore())[box].startswith("restored")
            assert subject.read(box) == "kept" and not left.exists()

    asyncio.run(exercise())


def test_a_restored_box_never_takes_the_loop_device_of_another(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            await subject.backups.back_up()
            device = await subject.device(box)
            await subject.lose(database=True)
            other = await subject.box("other")
            async with subject.sessions.begin() as session:
                await session.exec(update(Box).where(col(Box.id) == other).values(device=device))
            report = await subject.restore(box)
            assert report == {box: "failed, another box already has its loop device"}
            assert not subject.image(box).exists()

    asyncio.run(exercise())


def test_a_box_deleted_during_its_restore_stays_deleted(
    postgres_dsn: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box, restic = await subject.box("box"), subject.backups.restic
            await subject.backups.back_up()
            await subject.lose(database=False)
            restore = restic.restore

            async def slow(snapshot: Snapshot, target: Path) -> None:
                await restore(snapshot, target)
                await subject.boxes.delete(OWNER, box)

            monkeypatch.setattr(restic, "restore", slow)
            assert await subject.restore() == {box: "failed, it was deleted meanwhile"}
            assert not subject.image(box).exists()

    asyncio.run(exercise())


def test_the_list_shows_which_copies_are_behind(postgres_dsn: str, tmp_path: Path) -> None:
    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            names = ("current", "waiting", "overdue", "lost", "unknown", "used")
            boxes = {name: await subject.box(name) for name in names}

            async def review() -> tuple[bool, dict[str, str]]:
                report: dict[UUID, str] = {}
                complete = await subject.backups.review(report.__setitem__)
                states = {name: report[box].split(" ", 1) for name, box in boxes.items()}
                assert all(
                    (time == "never") is (name == "used") for name, (time, _) in states.items()
                )
                return complete, {name: state for name, (_, state) in states.items()}

            spec = replace(subject.spec, box_id=boxes["used"])
            await subject.life.submit(OWNER, "run", spec)
            await subject.backups.back_up()
            await subject.used(boxes["waiting"])
            async with subject.sessions.begin() as session:
                await session.exec(delete(Box).where(col(Box.id) == boxes["unknown"]))
            complete, states = await review()
            assert complete and states == {
                "current": "current",
                "waiting": "waiting",
                "overdue": "current",
                "lost": "current",
                "unknown": "not in the database",
                "used": "in use",
            }
            subject.image(boxes["lost"]).unlink()
            async with subject.sessions.begin() as session:
                long_ago = datetime.now(UTC) - timedelta(hours=2)
                await session.exec(
                    update(Box)
                    .where(col(Box.id) == boxes["overdue"])
                    .values(last_used_at=long_ago, backed_up_at=long_ago - timedelta(hours=1))
                )
            complete, states = await review()
            assert not complete
            assert states["overdue"] == "overdue"
            assert states["lost"] == "failing, its files are missing"

    asyncio.run(exercise())


def test_storage_that_never_answers_is_given_up(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("boxie.backup.restic.ANSWER_SECONDS", 1)
    password = tmp_path / "password"
    password.write_text("a password kept elsewhere")
    restic = Restic("rest:http://127.0.0.1:9/", password, tmp_path / "cache")
    with pytest.raises(ResticError, match=r"no answer in 1 s"):
        asyncio.run(restic.latest())


def test_the_command_restores_and_reports(postgres_dsn: str, tmp_path: Path) -> None:
    async def command(*action: str) -> tuple[int | None, str, str]:
        process = await asyncio.create_subprocess_exec(
            sys.executable,
            *("-c", "from boxie.bootstrap.box_backup import main; main()"),
            *("--dsn-file", str(tmp_path / "dsn"), "--boxes-dir", str(tmp_path / "data" / "boxes")),
            *("--repository", str(tmp_path / "repository")),
            *("--password-file", str(tmp_path / "password"), *action),
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
        )
        output, errors = await process.communicate()
        return process.returncode, output.decode(), errors.decode()

    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            dsn, password = tmp_path / "dsn", tmp_path / "password"
            dsn.write_text(postgres_dsn)
            dsn.chmod(0o600)
            password.chmod(0o644)
            status, _, errors = await command("list")
            assert status == 1 and "only its owner can open" in errors
            password.chmod(0o600)
            empty = "no boxes in the storage or the database\n"
            assert await command("restore") == (0, "", empty)
            box = await subject.box("box")
            await subject.backups.back_up()
            await subject.lose(database=False)
            status, output, _ = await command("list")
            assert status == 1 and output.endswith("failing, its files are missing\n")
            status, output, _ = await command("restore")
            assert status == 0 and output.startswith(f"{box} restored as of")
            status, output, _ = await command("list")
            assert status == 0 and output.endswith(" current\n")
            unknown = uuid4()
            status, output, _ = await command("restore", "--box", str(unknown))
            assert (status, output) == (1, f"{unknown} failed, it has no copy\n")

    asyncio.run(exercise())


def test_the_process_works_with_its_own_database_role(
    postgres_server: str, postgres_dsn: str, tmp_path: Path
) -> None:
    owner = conninfo_to_dict(postgres_dsn)
    name, password = f"box_backup_{uuid4().hex}", uuid4().hex
    role = sql.Identifier(name)
    server = make_conninfo(postgres_server, dbname=owner["dbname"])

    async def exercise() -> None:
        async with host(postgres_dsn, tmp_path) as subject:
            box = await subject.box("box")
            with psycopg.connect(server, autocommit=True) as admin:
                for statement in (
                    "CREATE ROLE {role} LOGIN PASSWORD {password}",
                    "GRANT CONNECT ON DATABASE {database} TO {role}",
                    "GRANT SELECT, INSERT, UPDATE ON boxes TO {role}",
                    "GRANT SELECT ON box_runs, box_copies TO {role}",
                ):
                    admin.execute(
                        sql.SQL(statement).format(
                            role=role,
                            password=sql.Literal(password),
                            database=sql.Identifier(str(owner["dbname"])),
                        )
                    )
            dsn = make_conninfo(postgres_dsn, user=name, password=password)
            async with session_database(dsn) as sessions:
                subject.backups.records = BoxBackupRecords(sessions)
                await subject.backups.back_up()
                await subject.lose(database=True)
                assert (await subject.restore())[box].startswith("restored")
                assert await subject.backups.review(lambda *_: None)

    try:
        asyncio.run(exercise())
    finally:
        with psycopg.connect(server, autocommit=True) as admin:
            admin.execute(sql.SQL("DROP OWNED BY {}").format(role))
            admin.execute(sql.SQL("DROP ROLE {}").format(role))
