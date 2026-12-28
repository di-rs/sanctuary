"""Repeatable lifecycle steps. PostgreSQL decides, the supervisor executes."""

from dataclasses import dataclass
from datetime import datetime
from uuid import UUID

from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import (
    EnsureRequest,
    SandboxRef,
    SandboxRequest,
    SupervisorObservation,
)
from boxie.domain.models import SandboxState, TerminationReason
from boxie.persistence.postgres import PostgresLifecycle
from boxie.sandbox.execution.supervisor import Supervisor


class CleanupPending(Exception):
    """The step made progress, but must run again before it is finished."""


class ProvisioningStopped(Exception):
    """The sandbox ended before it became ready, so it must not be started again."""


@dataclass(frozen=True)
class LifecycleFacts:
    absolute_deadline: datetime
    desired_stop: bool
    cleaned: bool
    is_job: bool
    was_ready: bool


class LifecycleOperations:
    def __init__(self, repository: PostgresLifecycle, supervisor: Supervisor) -> None:
        self.repository, self.supervisor = repository, supervisor

    async def _bind(self, request: SandboxRequest) -> UUID:
        if request.identity != self.supervisor.config.identity:
            raise BoxieError(404, "supervisor identity not found")
        boot = self.supervisor.boot_id
        # Binding a new boot settles unowned running jobs, so take them over first.
        if await self.supervisor.recover(request.sandbox_id):
            request = await self.repository.load_request(request.sandbox_id)
        if not await self.repository.bind_supervisor_boot(
            request.principal,
            request.identity,
            request.sandbox_id,
            request.generation,
            request.supervisor_boot_id,
            boot,
        ):
            raise BoxieError(409, "supervisor boot changed")
        return boot

    async def _record(self, observation: SupervisorObservation) -> None:
        await self.repository.record_observation(observation)

    async def facts(self, sandbox_id: UUID) -> LifecycleFacts:
        request = await self.repository.load_request(sandbox_id)
        if request.cleaned and sandbox_id in self.supervisor.records:
            await self.supervisor.compact()
            if sandbox_id in self.supervisor.records:
                raise CleanupPending("journal cleanup pending")
        return LifecycleFacts(
            absolute_deadline=request.absolute_deadline,
            desired_stop=request.desired_stop
            or request.state
            in (SandboxState.TERMINATING, SandboxState.TERMINATED, SandboxState.FAILED),
            cleaned=request.cleaned,
            is_job=request.spec.is_job,
            was_ready=request.was_ready,
        )

    async def ensure(self, sandbox_id: UUID) -> None:
        request = await self.repository.load_request(sandbox_id)
        if request.desired_stop:
            return
        await self._bind(request)
        record = self.supervisor.records.get(sandbox_id)
        if record is not None and record.state == SandboxState.READY:
            # Recovered from an earlier supervisor. Later configuration changes do not end it.
            await self._record(await self.supervisor.inspect(record.ref))
            return
        observation = await self.supervisor.ensure_ready(EnsureRequest.from_request(request))
        await self._record(observation)
        if observation.state != SandboxState.READY and not (
            request.spec.is_job and observation.reason == TerminationReason.EXITED
        ):
            raise ProvisioningStopped("provisioning stopped")

    async def inspect_and_renew(self, sandbox_id: UUID) -> None:
        request = await self.repository.load_request(sandbox_id)
        if (await self.facts(sandbox_id)).cleaned:
            return
        boot = await self._bind(request)
        ref = SandboxRef(sandbox_id, request.generation)
        try:
            observation = await self.supervisor.inspect(ref)
        except BoxieError as error:
            if error.status != 404:
                raise
            if request.was_ready and not request.desired_stop:
                # The journal was lost with its host, so nobody can take this sandbox over.
                await self.repository.terminate(
                    request.principal,
                    sandbox_id,
                    TerminationReason.SUPERVISOR_RESTART,
                    include_jobs=True,
                )
            return
        record = self.supervisor.records[ref.id]
        if self.supervisor._expiry(record) is not None:
            await self.supervisor._supervised_reconcile(record)
            observation = await self.supervisor.inspect(ref)
        if not request.desired_stop and observation.state in (
            SandboxState.ACCEPTED,
            SandboxState.PROVISIONING,
            SandboxState.READY,
        ):
            try:
                observation = await self.supervisor.renew_control_lease(ref, boot)
            except BoxieError as error:
                if error.status != 409:
                    raise
                observation = await self.supervisor.inspect(ref)
        if observation.reason is not None:
            await self.repository.terminate(
                request.principal, sandbox_id, observation.reason, include_jobs=True
            )
        await self._record(observation)

    async def request_stop(self, sandbox_id: UUID, reason: TerminationReason) -> None:
        request = await self.repository.load_request(sandbox_id)
        if reason == TerminationReason.EXPIRED and request.spec.is_job:
            # A job that ended in time keeps its result, even if nobody was watching.
            await self.supervisor.recover(sandbox_id)
            if self.supervisor.collecting(sandbox_id):
                raise CleanupPending("job result pending")
        await self.repository.terminate(request.principal, sandbox_id, reason, include_jobs=True)

    async def remove(self, sandbox_id: UUID) -> None:
        if (await self.facts(sandbox_id)).cleaned:
            return
        request = await self.repository.load_request(sandbox_id)
        if not request.desired_stop:
            raise BoxieError(409, "stop must be committed to SQL before removal")
        await self._bind(request)
        await self.supervisor.initialize(EnsureRequest.from_request(request), cleanup=True)
        observation = await self.supervisor.remove(
            SandboxRef(sandbox_id, request.generation),
            request.reason or TerminationReason.REQUESTED,
        )
        await self._record(observation)
        # A racing boot transition or newer observation can reject the report.
        # Only committed SQL finality proves that this sandbox is finished.
        if not (await self.facts(sandbox_id)).cleaned:
            raise CleanupPending("physical cleanup pending")
