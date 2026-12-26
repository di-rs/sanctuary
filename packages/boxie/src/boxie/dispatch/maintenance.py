"""Twice-daily cleanup of expired results, retired artifacts and settled journal records."""

import asyncio
import logging
from collections.abc import Awaitable, Callable

from boxie.persistence.postgres import PostgresLifecycle
from boxie.persistence.postgres_artifacts import PostgresArtifactStore
from boxie.sandbox.execution.supervisor import Supervisor

logger = logging.getLogger(__name__)

INTERVAL_SECONDS = 12 * 60 * 60
RETRY_SECONDS = 60


class Maintenance:
    def __init__(
        self,
        repository: PostgresLifecycle,
        supervisor: Supervisor,
        artifacts: PostgresArtifactStore,
    ) -> None:
        self.repository, self.supervisor, self.artifacts = repository, supervisor, artifacts

    async def collect_artifacts(self) -> None:
        while await self.artifacts.collect() > 0:
            pass
        while True:
            await self.artifacts.collect_orphans()
            if self.artifacts._scan is None:
                break

    async def purge_expired(self) -> None:
        await self.supervisor.compact()
        while await self.repository.purge_retained() == 1000:
            pass

    async def _repeat(self, operation: Callable[[], Awaitable[None]]) -> None:
        while True:
            try:
                await operation()
            except Exception:
                logger.warning("maintenance failed; retry pending")
                await asyncio.sleep(RETRY_SECONDS)
            else:
                await asyncio.sleep(INTERVAL_SECONDS)

    async def run(self) -> None:
        async with asyncio.TaskGroup() as group:
            group.create_task(self._repeat(self.collect_artifacts))
            group.create_task(self._repeat(self.purge_expired))
