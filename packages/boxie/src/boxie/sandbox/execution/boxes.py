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
from boxie.sandbox.workspace import attach_image, create_image, delete_image, remove_device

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

    async def _prepare(self, request: EnsureRequest, box_id: UUID) -> None:
        async with self._files:
            # The run may have ended, and its box been deleted, while this waited.
            box = await self.records.reserved(request.principal, request.ref.id, box_id)
            if not box.initialized:
                await asyncio.to_thread(create_image, self._image(box_id), box.workspace_bytes)
                await self.records.initialized(box_id)

    @asynccontextmanager
    async def attached(self, request: EnsureRequest) -> AsyncIterator[dict[str, Any]]:
        """Keep the workspace attached while Docker creates and starts its container.

        Docker's mount holds it afterwards. Without either, the kernel detaches it, so a
        container started late finds no workspace instead of another run's.
        """
        box_id = request.spec.box_id
        if box_id is None:
            raise ValueError("the run has no box")
        box = await self.records.reserved(request.principal, request.ref.id, box_id)
        image = self._image(box.id)
        if not box.initialized:
            # A cancelled run cannot stop the thread, so deletion waits for it instead.
            preparing = asyncio.create_task(self._prepare(request, box.id))
            self._preparing.add(preparing)
            preparing.add_done_callback(self._preparing.discard)
            await asyncio.shield(preparing)
        attaching = asyncio.create_task(asyncio.to_thread(attach_image, image, box.device))
        try:
            descriptor = await asyncio.shield(attaching)
        except asyncio.CancelledError:
            attaching.add_done_callback(_abandon)
            raise
        try:
            yield {
                "Type": "volume",
                "Source": self._volume(box.id),
                "Target": "/workspace",
                "VolumeOptions": {
                    "NoCopy": True,
                    "Labels": {"boxie.host": self.identity.host_id, "boxie.box": str(box.id)},
                    "DriverConfig": {
                        "Name": "local",
                        "Options": {
                            "type": "ext4",
                            "device": f"/dev/loop{box.device}",
                            "o": "nosuid,nodev",
                        },
                    },
                },
            }
        finally:
            os.close(descriptor)

    async def collect(self) -> None:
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
