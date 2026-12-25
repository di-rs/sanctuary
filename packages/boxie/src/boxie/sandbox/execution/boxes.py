"""Provide a saved workspace to one sandbox, and delete workspaces nobody wants any more."""

import asyncio
import logging
import os
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager, suppress
from datetime import timedelta
from pathlib import Path
from typing import Any, Protocol
from uuid import UUID

from boxie.domain.lifecycle import EnsureRequest
from boxie.domain.models import SupervisorIdentity
from boxie.persistence.boxes import BoxRecords
from boxie.sandbox.capture_binary import BOX_ORIGINAL_DIRECTORY
from boxie.sandbox.workspace import (
    attach_image,
    copy_image,
    create_image,
    delete_image,
    remove_device,
)

logger = logging.getLogger(__name__)

COLLECT_SECONDS = 30
RETENTION = timedelta(days=7)


class VolumeDocker(Protocol):
    async def delete_volume(self, name: str) -> None: ...


class BoxWorkspaces:
    def __init__(
        self,
        records: BoxRecords,
        docker: VolumeDocker,
        root: Path,
        identity: SupervisorIdentity,
        idle: timedelta,
    ) -> None:
        self.records, self.docker, self.root = records, docker, root
        self.identity, self.idle = identity, idle
        self._files = asyncio.Lock()
        self._preparing: set[asyncio.Task[None]] = set()

    def _image(self, box_id: UUID) -> Path:
        return self.root / f"{box_id}.img"

    def _volume(self, box_id: UUID) -> str:
        return f"boxie-{self.identity.installation_id.hex}-box-{box_id.hex}"

    def _scratch(self, sandbox_id: UUID, device: int) -> Path:
        # The name is all that is left to clean up by once the run's record is gone.
        return self.root / f"dry-run-{sandbox_id}-{device}.img"

    def _scratch_volume(self, sandbox_id: UUID) -> str:
        return f"boxie-{self.identity.installation_id.hex}-dry-run-{sandbox_id.hex}"

    async def _prepare(self, request: EnsureRequest, box_id: UUID) -> None:
        async with self._files:
            # The run may have ended, and its box been deleted, while this waited.
            box, scratch = await self.records.reserved(request.principal, request.ref.id, box_id)
            if not box.initialized:
                await asyncio.to_thread(create_image, self._image(box_id), box.workspace_bytes)
                await self.records.initialized(box_id)
            if scratch is not None:
                await asyncio.to_thread(
                    copy_image, self._image(box_id), self._scratch(request.ref.id, scratch)
                )

    @asynccontextmanager
    async def _held(self, image: Path, device: int) -> AsyncIterator[None]:
        attaching = asyncio.create_task(asyncio.to_thread(attach_image, image, device))
        try:
            descriptor = await asyncio.shield(attaching)
        except asyncio.CancelledError:
            attaching.add_done_callback(_abandon)
            raise
        try:
            yield
        finally:
            os.close(descriptor)

    def _mount(self, box_id: UUID, volume: str, device: int, target: str) -> dict[str, Any]:
        return {
            "Type": "volume",
            "Source": volume,
            "Target": target,
            "ReadOnly": target != "/workspace",
            "VolumeOptions": {
                "NoCopy": True,
                "Labels": {"boxie.host": self.identity.host_id, "boxie.box": str(box_id)},
                "DriverConfig": {
                    "Name": "local",
                    "Options": {
                        "type": "ext4",
                        "device": f"/dev/loop{device}",
                        "o": "nosuid,nodev",
                    },
                },
            },
        }

    @asynccontextmanager
    async def attached(self, request: EnsureRequest) -> AsyncIterator[list[dict[str, Any]]]:
        """Keep the workspace attached while Docker creates and starts its container.

        Docker's mount holds it afterwards. Without either, the kernel detaches it, so a
        container started late finds no workspace instead of another run's.
        """
        box_id = request.spec.box_id
        if box_id is None:
            raise ValueError("the run has no box")
        box, scratch = await self.records.reserved(request.principal, request.ref.id, box_id)
        if not box.initialized or scratch is not None:
            # A cancelled run cannot stop the thread, so deletion waits for it instead.
            preparing = asyncio.create_task(self._prepare(request, box.id))
            self._preparing.add(preparing)
            preparing.add_done_callback(self._preparing.discard)
            await asyncio.shield(preparing)
        original = self._held(self._image(box.id), box.device)
        if scratch is None:
            async with original:
                yield [self._mount(box.id, self._volume(box.id), box.device, "/workspace")]
            return
        async with original, self._held(self._scratch(request.ref.id, scratch), scratch):
            yield [
                self._mount(box.id, self._volume(box.id), box.device, BOX_ORIGINAL_DIRECTORY),
                self._mount(box.id, self._scratch_volume(request.ref.id), scratch, "/workspace"),
            ]

    async def _discard_scratch(self) -> None:
        async with self._files:
            # A crash while copying leaves only a partial file, under the same stem.
            files = await asyncio.to_thread(lambda: list(self.root.glob("dry-run-*")))
            for stem in {file.stem for file in files}:
                sandbox, device = stem.removeprefix("dry-run-").rsplit("-", 1)
                if await self.records.running(UUID(sandbox)):
                    continue
                try:
                    await self.docker.delete_volume(self._scratch_volume(UUID(sandbox)))
                    await asyncio.to_thread(
                        delete_image, self._scratch(UUID(sandbox), int(device)), int(device)
                    )
                except Exception:
                    logger.warning("dry run copy deletion failed; retry pending: %s", sandbox)

    async def collect(self) -> None:
        await self._discard_scratch()
        await self.records.expire(self.idle)
        # The host gives any unused loop device to whoever asks for one.
        for device in await self.records.idle_devices():
            with suppress(OSError):
                await asyncio.to_thread(remove_device, device)
        for box in await self.records.deleting():
            try:
                await self.docker.delete_volume(self._volume(box.id))
                async with self._files:
                    await asyncio.to_thread(delete_image, self._image(box.id), box.device)
                    await self.records.collected(box.id)
            except Exception:
                logger.warning("box deletion failed; retry pending: %s", box.id)
        await self.records.purge(RETENTION)

    async def run(self) -> None:
        while True:
            try:
                await self.collect()
            except Exception:
                logger.warning("box collection failed; retry pending")
            await asyncio.sleep(COLLECT_SECONDS)


def _abandon(attaching: asyncio.Task[int]) -> None:
    if not attaching.cancelled() and attaching.exception() is None:
        os.close(attaching.result())
