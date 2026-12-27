"""Run restic, which encrypts, deduplicates and stores the copies."""

import asyncio
import json
import os
import signal
from datetime import datetime
from pathlib import Path
from uuid import UUID

from pydantic import BaseModel, TypeAdapter

HOST = "boxie"
TAG = "box="
MISSING_REPOSITORY = 10
RUN_SECONDS = 6 * 60 * 60
STOP_SECONDS = 20


class ResticError(Exception):
    def __init__(self, action: str, code: int | None, detail: str) -> None:
        super().__init__(f"restic {action} failed ({code}): {detail}")
        self.code = code


class Snapshot(BaseModel):
    id: str
    time: datetime
    tags: list[str] = []

    @property
    def box_id(self) -> UUID | None:
        for tag in self.tags:
            if tag.startswith(TAG):
                try:
                    return UUID(tag.removeprefix(TAG))
                except ValueError:
                    return None
        return None


_SNAPSHOTS = TypeAdapter(list[Snapshot])


class Restic:
    def __init__(
        self,
        repository: str,
        password_file: Path,
        cache: Path,
        credentials_file: Path | None = None,
        *,
        program: str = "restic",
    ) -> None:
        self.program = program
        self.environment = {
            **os.environ,
            "RESTIC_REPOSITORY": repository,
            "RESTIC_PASSWORD_FILE": str(password_file),
            "RESTIC_CACHE_DIR": str(cache),
        }
        if credentials_file is not None:
            self.environment["AWS_SHARED_CREDENTIALS_FILE"] = str(credentials_file)

    async def _run(self, action: str, *arguments: str, directory: Path | None = None) -> bytes:
        process = await asyncio.create_subprocess_exec(
            self.program,
            action,
            *arguments,
            cwd=directory,
            env=self.environment,
            stdin=asyncio.subprocess.DEVNULL,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
        )
        try:
            async with asyncio.timeout(RUN_SECONDS):
                output, errors = await process.communicate()
        except BaseException:
            await _stop(process)
            raise
        if process.returncode:
            raise ResticError(action, process.returncode, _message(errors))
        return output

    async def prepare(self) -> None:
        """Create the repository on first use, and drop locks that a crash left behind."""
        try:
            await self._run("cat", "config")
        except ResticError as error:
            if error.code != MISSING_REPOSITORY:
                raise
            await self._run("init")
        await self._run("unlock")

    async def save(self, box_id: UUID, directory: Path) -> None:
        names = sorted(path.name for path in directory.iterdir())
        await self._run(
            "backup",
            *("--quiet", "--host", HOST, "--tag", f"{TAG}{box_id}", "--group-by", "host,tags"),
            *names,
            directory=directory,
        )
        await self._run(
            "forget",
            *("--quiet", "--tag", f"{TAG}{box_id}", "--group-by", "host"),
            *("--keep-last", "1", "--keep-daily", "7"),
        )

    async def latest(self) -> dict[UUID, Snapshot]:
        found: dict[UUID, Snapshot] = {}
        for snapshot in _SNAPSHOTS.validate_json(await self._run("snapshots", "--json")):
            box_id = snapshot.box_id
            if box_id is not None and (box_id not in found or found[box_id].time < snapshot.time):
                found[box_id] = snapshot
        return found

    async def read(self, snapshot: Snapshot, name: str) -> bytes:
        return await self._run("dump", snapshot.id, name)

    async def restore(self, snapshot: Snapshot, target: Path) -> None:
        await self._run(
            "restore", snapshot.id, "--quiet", "--target", str(target), "--sparse", "--verify"
        )

    async def forget(self, box_id: UUID) -> None:
        await self._run("forget", "--quiet", "--tag", f"{TAG}{box_id}", "--unsafe-allow-remove-all")

    async def prune(self) -> None:
        await self._run("prune", "--quiet")


def _message(errors: bytes) -> str:
    lines = errors.decode(errors="replace").strip().splitlines()
    try:
        return str(json.loads(lines[-1])["message"]).splitlines()[0]
    except ValueError, LookupError, TypeError:
        return " ".join(lines[-3:]) or "no message"


async def _stop(process: asyncio.subprocess.Process) -> None:
    """Let restic remove its repository lock before it ends."""
    if process.returncode is not None:
        return
    process.send_signal(signal.SIGINT)
    draining = asyncio.create_task(process.communicate())
    done, _ = await asyncio.wait({draining}, timeout=STOP_SECONDS)
    if not done:
        process.kill()
        await draining
