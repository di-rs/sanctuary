"""Back up saved boxes after their runs, and bring them back on this host or a new one."""

import asyncio
import logging
import os
import shutil
import time
from collections.abc import Callable
from contextlib import suppress
from datetime import UTC, datetime, timedelta
from pathlib import Path
from uuid import UUID

from pydantic import BaseModel, ConfigDict

from boxie.backup.restic import Restic, ResticError, Snapshot
from boxie.domain.errors import BoxieError
from boxie.persistence.atomic import atomic_write, sync_directory
from boxie.persistence.box_backups import BoxBackupRecords
from boxie.persistence.models import Box
from boxie.sandbox.workspace import copy_image, is_attached

logger = logging.getLogger(__name__)

POLL_SECONDS = 15
RETRY_SECONDS = 60
PRUNE_SECONDS = 24 * 60 * 60
REMIND_SECONDS = 60 * 60
OVERDUE = timedelta(hours=1)
IMAGE, DESCRIPTION = "workspace.img", "box.json"
# Inside the images, because a link cannot cross two mounts.
WORK, CACHE = ".backup", "cache"
KEPT = "kept, its files are on this host"


class BoxDescription(BaseModel):
    """Enough to give the box back to its owner without the original database."""

    model_config = ConfigDict(frozen=True, extra="ignore")

    id: UUID
    consumer_id: str
    idempotency_key: str
    workspace_bytes: int
    device: int
    created_at: datetime
    last_used_at: datetime


class BoxBackups:
    def __init__(
        self,
        records: BoxBackupRecords,
        restic: Restic,
        images: Path,
        *,
        monotonic: Callable[[], float] = time.monotonic,
    ) -> None:
        self.records, self.restic, self.monotonic = records, restic, monotonic
        self.images, self.work = images, images / WORK
        self._prune_at = 0.0
        self._failing: dict[UUID, float] = {}

    def _image(self, box_id: UUID) -> Path:
        return self.images / f"{box_id}.img"

    def _clear(self) -> None:
        """Remove files that a killed process left, which nothing else would delete."""
        for path in self.work.glob("*"):
            if path.name != CACHE:
                shutil.rmtree(path)

    def _directory(self, name: str) -> Path:
        directory = self.work / name
        shutil.rmtree(directory, ignore_errors=True)
        directory.mkdir(mode=0o700, parents=True)
        return directory

    def _stage(self, box: Box, directory: Path) -> None:
        # An older database can miss a run that still has the box.
        if is_attached(box.device):
            raise RuntimeError("the box is still attached")
        copy_image(self._image(box.id), directory / IMAGE, reserve=False)
        if is_attached(box.device):
            raise RuntimeError("the box was attached during the copy")
        description = BoxDescription.model_validate(box, from_attributes=True)
        atomic_write(directory / DESCRIPTION, description.model_dump_json().encode(), mode=0o600)

    async def _back_up(self, box: Box) -> None:
        directory = await asyncio.to_thread(self._directory, "staged")
        try:
            await asyncio.to_thread(self._stage, box, directory)
            # A run that began meanwhile may have changed the image under the copy.
            if await self.records.untouched(box):
                await self.records.started(box)
                await self.restic.save(box.id, directory)
                await self.records.backed_up(box)
        finally:
            await asyncio.to_thread(shutil.rmtree, directory, True)

    async def back_up(self) -> None:
        for deleted in await self.records.forgotten():
            await self.restic.forget(deleted)
            await self.records.dropped(deleted)
        for box in await self.records.due():
            try:
                await self._back_up(box)
                self._failing.pop(box.id, None)
            except ResticError:
                raise
            except Exception:
                if self.monotonic() >= self._failing.get(box.id, 0):
                    logger.warning("box backup failed; retry pending: %s", box.id)
                    self._failing[box.id] = self.monotonic() + REMIND_SECONDS
        if self.monotonic() >= self._prune_at:
            # An older database can miss that a box has copies.
            for box_id in await self.records.deleted(list(await self.restic.latest())):
                await self.restic.forget(box_id)
            await self.restic.prune()
            self._prune_at = self.monotonic() + PRUNE_SECONDS

    async def run(self) -> None:
        await asyncio.to_thread(self._clear)
        prepared, available, remind_at = False, True, 0.0
        while True:
            try:
                if not prepared:
                    await self.restic.prepare()
                    prepared = True
                await self.back_up()
                if not available:
                    logger.info("box backups recovered")
                available, remind_at = True, 0.0
            except Exception as error:
                if self.monotonic() >= remind_at:
                    remind_at = self.monotonic() + REMIND_SECONDS
                    detail = error if isinstance(error, ResticError) else type(error).__name__
                    logger.warning("box backups unavailable; retry pending: %s", detail)
                # Preparing again removes a lock that a killed process left, once it is stale.
                prepared = available = False
            await asyncio.sleep(POLL_SECONDS if available else RETRY_SECONDS)

    async def review(self, report: Callable[[UUID, str], None]) -> bool:
        """Print each box with its copy. Return whether every copy is as new as it should be."""
        snapshots = await self.restic.latest()
        boxes = {box.id: box for box in await self.records.saved()}
        pending = {box.id for box in await self.records.due()}
        complete = True
        for box_id in sorted(snapshots.keys() | boxes.keys()):
            snapshot, box = snapshots.get(box_id), boxes.get(box_id)
            copied = snapshot.time.isoformat(timespec="seconds") if snapshot else "never"
            if box is None:
                state = "not in the database"
            elif not self._image(box_id).exists():
                state, complete = "failing, its files are missing", False
            elif box_id not in pending:
                current = box.backed_up_at is not None and box.backed_up_at >= box.last_used_at
                state = "current" if current else "in use"
            elif box.last_used_at < datetime.now(UTC) - OVERDUE:
                state, complete = "overdue", False
            else:
                state = "waiting"
            report(box_id, f"{copied} {state}")
        return complete

    async def _place(self, description: BoxDescription, snapshot: Snapshot) -> None:
        directory = await asyncio.to_thread(self._directory, f"restored-{description.id}")
        try:
            await self.restic.restore(snapshot, directory)
            await asyncio.to_thread(self._check, description, directory / IMAGE)
            # Recorded first: a crash in between leaves files missing, which a retry repairs.
            await self.records.restored(description)
            await asyncio.to_thread(self._publish, description, directory / IMAGE)
        finally:
            await asyncio.to_thread(shutil.rmtree, directory, True)

    def _check(self, description: BoxDescription, restored: Path) -> None:
        descriptor = os.open(restored, os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC)
        try:
            if os.fstat(descriptor).st_size != description.workspace_bytes:
                raise ValueError("the copy has the wrong size")
            os.fchmod(descriptor, 0o600)
            os.posix_fallocate(descriptor, 0, description.workspace_bytes)
            os.fsync(descriptor)
        finally:
            os.close(descriptor)

    def _publish(self, description: BoxDescription, restored: Path) -> None:
        self.images.mkdir(mode=0o700, parents=True, exist_ok=True)
        # Unlike a rename, a link never replaces an image that appeared meanwhile.
        os.link(restored, self._image(description.id))
        sync_directory(self.images)

    def _present(self) -> list[UUID]:
        found = []
        for image in self.images.glob("*.img"):
            with suppress(ValueError):
                found.append(UUID(image.stem))
        return found

    async def _restore(self, box_id: UUID, snapshot: Snapshot | None) -> str:
        if snapshot is None:
            if not self._image(box_id).exists():
                raise BoxieError(404, "it has no copy")
            if not await self.records.kept(box_id):
                raise BoxieError(404, "neither the database nor a copy says whose files these are")
            return KEPT
        description = BoxDescription.model_validate_json(
            await self.restic.read(snapshot, DESCRIPTION)
        )
        if description.id != box_id:
            raise ValueError("the copy describes another box")
        refusal = await self.records.refusal(description)
        if refusal is not None:
            return refusal
        if self._image(box_id).exists():
            await self.records.restored(description, from_copy=False)
            return KEPT
        await self._place(description, snapshot)
        return f"restored as of {description.last_used_at.isoformat(timespec='seconds')}"

    async def restore(self, wanted: list[UUID], report: Callable[[UUID, str], None]) -> bool:
        """Restore each box whose files are missing. Return whether every box ended well."""
        await asyncio.to_thread(self._clear)
        snapshots = await self.restic.latest()
        complete = True
        if not wanted:
            wanted = sorted(snapshots, key=lambda item: snapshots[item].time)
            others = {
                *(box.id for box in await self.records.saved()),
                *await asyncio.to_thread(self._present),
            }
            wanted += sorted(others - await self.records.collecting() - snapshots.keys())
        for box_id in wanted:
            try:
                report(box_id, await self._restore(box_id, snapshots.get(box_id)))
            except Exception as error:
                report(box_id, f"failed, {error}")
                complete = False
        return complete
