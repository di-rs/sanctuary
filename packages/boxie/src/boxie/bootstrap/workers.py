"""Dispatch and maintenance embedded in the supervisor, the only owner of Docker."""

import asyncio
import logging
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from uuid import UUID

from boxie.dispatch.dispatcher import Dispatcher, Listen, Origin
from boxie.dispatch.maintenance import Maintenance
from boxie.dispatch.operations import LifecycleOperations
from boxie.domain.lifecycle import SupervisorObservation
from boxie.persistence.outbox import PostgresOutbox
from boxie.persistence.postgres import PostgresLifecycle
from boxie.persistence.postgres_artifacts import PostgresArtifactStore
from boxie.sandbox.execution.boxes import BoxWorkspaces
from boxie.sandbox.execution.supervisor import Supervisor


def create_dispatcher(
    repository: PostgresLifecycle,
    supervisor: Supervisor,
    *,
    listen: Listen | None = None,
    origin: Origin | None = None,
) -> Dispatcher:
    return Dispatcher(
        PostgresOutbox(repository.sessions, supervisor.config.identity),
        LifecycleOperations(repository, supervisor),
        listen=listen,
        origin=origin,
    )


async def _project_recovered(operations: LifecycleOperations, identifier: UUID) -> None:
    try:
        async with asyncio.timeout(5):
            await operations.inspect_and_renew(identifier)
    except Exception:
        # Normal lifecycle inspection retries when PostgreSQL is available again.
        logging.getLogger(__name__).warning("recovery projection pending for %s", identifier)


@asynccontextmanager
async def dispatching(
    dispatcher: Dispatcher,
    artifacts: PostgresArtifactStore | None = None,
    boxes: BoxWorkspaces | None = None,
) -> AsyncIterator[None]:
    operations = dispatcher.operations
    repository, supervisor = operations.repository, operations.supervisor

    async def project(observation: SupervisorObservation) -> None:
        before = await repository.load_request(observation.sandbox_id)
        accepted = await repository.record_observation(observation)
        if accepted and not before.desired_stop and before.state != observation.state:
            dispatcher.wake(observation.sandbox_id)

    supervisor.observer = project
    try:
        await repository.apply_capacity()
        # Bind retained sandboxes to this boot and report what startup found in Docker
        # before this supervisor says that it is ready.
        await asyncio.gather(
            *(
                _project_recovered(operations, record.id)
                for record in list(supervisor.records.values())
            )
        )
        await supervisor.compact()
        async with dispatcher.running(), asyncio.TaskGroup() as group:
            background = []
            if artifacts is not None:
                maintenance = Maintenance(repository, supervisor, artifacts)
                background.append(group.create_task(maintenance.run()))
            if boxes is not None:
                background.append(group.create_task(boxes.run()))
            try:
                yield
            finally:
                for task in background:
                    task.cancel()
    finally:
        supervisor.observer = None
