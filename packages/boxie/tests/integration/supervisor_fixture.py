"""Production supervisor bootstrap with test-only collection entry/completion markers.

The wrapper repeats collection every second and changes nothing about how it runs.
"""

from itertools import count
from pathlib import Path
from uuid import uuid4

import boxie.bootstrap.supervisor
import boxie.dispatch.maintenance
from boxie.persistence.postgres_artifacts import PostgresArtifactStore

BOOT = uuid4().hex
RUNS = count()


class ObservedArtifacts(PostgresArtifactStore):
    async def collect(self, limit: int = 100) -> int:
        marker = Path("/faults") / f"collection-{BOOT}-{next(RUNS)}"
        marker.with_suffix(".entered").touch()
        try:
            return await super().collect(limit)
        finally:
            marker.with_suffix(".completed").touch()


if __name__ == "__main__":
    vars(boxie.bootstrap.supervisor)["PostgresArtifactStore"] = ObservedArtifacts
    boxie.dispatch.maintenance.INTERVAL_SECONDS = 1
    boxie.bootstrap.supervisor.main()
