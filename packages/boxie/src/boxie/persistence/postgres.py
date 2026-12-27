"""Transactional lifecycle authority, expressed through mapped SQLModel records."""

import asyncio
import hashlib
import json
from dataclasses import asdict
from datetime import datetime, timedelta
from typing import cast
from uuid import UUID, uuid4

from sqlalchemy import delete, func, update
from sqlmodel import col, select
from sqlmodel.ext.asyncio.session import AsyncSession

from boxie.application.admission import (
    AdmissionReadiness,
    BoxPolicy,
    DependencyCheck,
    JobPolicy,
)
from boxie.application.ports import AdmissionProfileResolver
from boxie.contracts.consumer import SpecWire, ViewWire, spec_wire
from boxie.contracts.execution import SnapshotWire
from boxie.contracts.jobs import JobCancellationView, JobResultView, JobState, JobView
from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import SandboxRequest, SupervisorObservation
from boxie.domain.models import (
    Principal,
    SandboxSpec,
    SandboxState,
    SandboxView,
    SupervisorIdentity,
    TerminationReason,
)
from boxie.observability.events import DiagnosticSink, Transition, deliver, emit
from boxie.observability.telemetry.context import current_request_id
from boxie.persistence.boxes import release_box, reserve_box, reserve_copy
from boxie.persistence.database import SessionFactory
from boxie.persistence.jobs import RETENTION, job_files, job_result, job_view, settle_interrupted
from boxie.persistence.models import (
    Artifact,
    BoxRun,
    CapacitySlot,
    Job,
    JobResult,
    Outbox,
    Sandbox,
    SandboxArtifactRef,
    SupervisorObservationRecord,
    select_owned_sandbox_for_update,
)
from boxie.persistence.notifications import COMMANDS_CHANNEL
from boxie.persistence.session import consumer_session, keyed_lock


def view(row: Sandbox) -> SandboxView:
    return ViewWire(
        id=row.id,
        state=row.state,
        created_at=row.accepted_at,
        absolute_deadline=row.absolute_deadline,
        reason=row.reason,
        cleanup_pending=row.cleanup_pending,
    ).domain()


class PostgresLifecycle:
    def __init__(
        self,
        sessions: SessionFactory,
        resolver: AdmissionProfileResolver,
        identity: SupervisorIdentity,
        dependencies: DependencyCheck,
        readiness: AdmissionReadiness | None = None,
        *,
        diagnostics: DiagnosticSink = emit,
        job_policy: JobPolicy | None = None,
        box_policy: BoxPolicy | None = None,
        capacity: int | None = None,
    ) -> None:
        self.capacity = capacity
        self.sessions, self.resolver, self.identity = sessions, resolver, identity
        self.diagnostics = diagnostics
        self.job_policy = job_policy or JobPolicy()
        self.box_policy = box_policy or BoxPolicy()
        self.dependencies, self.readiness = dependencies, readiness or AdmissionReadiness()

    async def _ready(self, session: AsyncSession) -> bool:
        backlog, oldest = (
            await session.exec(
                select(func.count(col(Outbox.id)), func.min(col(Outbox.created_at))).where(
                    col(Outbox.delivered_at).is_(None), col(Outbox.kind).in_(["start", "stop"])
                )
            )
        ).one()
        now = cast(datetime, await session.scalar(select(func.clock_timestamp())))
        age = (now - oldest).total_seconds() if oldest is not None else 0
        if backlog >= self.readiness.max_backlog or age > self.readiness.oldest_command_seconds:
            return False
        try:
            async with asyncio.timeout(self.readiness.dependency_timeout_seconds):
                return await self.dependencies()
        except Exception:
            return False

    async def ready(self) -> bool:
        try:
            async with asyncio.timeout(self.readiness.dependency_timeout_seconds + 1):
                async with self.sessions() as session:
                    return await self._ready(session)
        except Exception:
            return False

    async def submit(
        self, principal: Principal, idempotency_key: str, spec: SandboxSpec
    ) -> SandboxView:
        return await self.get(principal, await self._admit(principal, idempotency_key, spec))

    async def submit_job(
        self, principal: Principal, idempotency_key: str, spec: SandboxSpec
    ) -> JobView:
        return await self.get_job(principal, await self._admit(principal, idempotency_key, spec))

    async def get_job(self, principal: Principal, identifier: UUID) -> JobView:
        async with consumer_session(self.sessions) as session:
            return await job_view(session, principal, identifier)

    async def cancel_job(self, principal: Principal, identifier: UUID) -> JobCancellationView:
        async with consumer_session(self.sessions) as session:
            # Lock in completion/cleanup order. The job lock also serializes
            # the queued transition with the one-time authorization update.
            row = await self._lock_sandbox(session, principal, identifier)
            job = await session.scalar(
                select(Job)
                .where(Job.id == identifier, Job.consumer_id == principal.consumer_id)
                .with_for_update()
            )
            if job is None:
                raise BoxieError(404, "job not found")
            event = None
            if row is not None and job.state not in (JobState.SUCCEEDED, JobState.FAILED):
                event = await self._request_stop(session, row, TerminationReason.REQUESTED)
                if job.state == JobState.QUEUED:
                    job.state = JobState.NOT_STARTED.value
                    # No authorized attempt can publish output. Physical cleanup
                    # still owns the slot and artifact reference.
                    row.reserved_result_bytes = 0
            result = JobCancellationView(
                id=identifier,
                state=JobState(job.state),
                cleanup_pending=row is not None and row.cleaned_at is None,
            )
        if event is not None:
            deliver(self.diagnostics, event)
        return result

    async def get_result(self, principal: Principal, identifier: UUID) -> JobResultView:
        async with consumer_session(self.sessions) as session:
            return await job_result(session, principal, identifier)

    async def get_files(self, principal: Principal, identifier: UUID) -> bytes:
        async with consumer_session(self.sessions) as session:
            return await job_files(session, principal, identifier)

    async def _admit(self, principal: Principal, idempotency_key: str, spec: SandboxSpec) -> UUID:
        if not 1 <= len(idempotency_key) <= 200:
            raise BoxieError(422, "invalid idempotency key")
        normalized = spec_wire(spec).model_dump(mode="json")
        digest = hashlib.sha256(
            json.dumps(normalized, sort_keys=True, separators=(",", ":")).encode()
        ).hexdigest()
        try:
            async with consumer_session(self.sessions) as session:
                # The reads after an advisory lock must see a preceding holder's
                # committed key and reservation, even on a repeatable-read database.
                _ = await session.connection(
                    execution_options={"isolation_level": "READ COMMITTED"}
                )
                await keyed_lock(session, json.dumps([principal.consumer_id, idempotency_key]))
                receipt = (
                    await session.exec(
                        select(Job).where(
                            Job.consumer_id == principal.consumer_id,
                            Job.idempotency_key == idempotency_key,
                        )
                    )
                ).one_or_none()
                if receipt:
                    if not spec.is_job or receipt.request_hash != digest:
                        raise BoxieError(409, "idempotency key reused for different request")
                    return receipt.id
                old = (
                    await session.exec(
                        select(Sandbox).where(
                            Sandbox.consumer_id == principal.consumer_id,
                            Sandbox.idempotency_key == idempotency_key,
                        )
                    )
                ).one_or_none()
                if old:
                    if old.request_hash != digest:
                        raise BoxieError(409, "idempotency key reused for different request")
                    return old.id
                if spec.is_job and spec.profile_id not in self.job_policy.profile_grants.get(
                    principal.consumer_id, ()
                ):
                    raise BoxieError(403, "job profile not granted to consumer")
                if not await self._ready(session):
                    raise BoxieError(503, "supervisor not ready for new admission")
                async with asyncio.timeout(self.readiness.dependency_timeout_seconds):
                    snapshot, policy = await self.resolver.resolve_admission(spec)
                artifact = (
                    await session.exec(
                        select(Artifact).where(Artifact.id == spec.artifact_id).with_for_update()
                    )
                ).one_or_none()
                if artifact is None or artifact.consumer_id != principal.consumer_id:
                    raise BoxieError(404, "artifact not found")
                if artifact.retired:
                    raise BoxieError(409, "artifact is retired")
                identifier = uuid4()
                if spec.box_id is not None:
                    box = await reserve_box(session, principal, spec.box_id)
                    if spec.dry_run:
                        await reserve_copy(session, principal, identifier, box, self.box_policy)
                if spec.is_job:
                    await self._check_output_budget(
                        session, principal, snapshot.limits.output_bytes
                    )
                available = select(CapacitySlot).where(col(CapacitySlot.sandbox_id).is_(None))
                if principal.consumer_id not in self.job_policy.priority_consumers:
                    available = available.where(CapacitySlot.slot > self.job_policy.reserved_slots)
                    if self.job_policy.per_consumer_slots is not None:
                        await keyed_lock(session, json.dumps(["slot-quota", principal.consumer_id]))
                        used = await session.scalar(
                            select(func.count())
                            .select_from(CapacitySlot)
                            .join(Sandbox, col(Sandbox.id) == col(CapacitySlot.sandbox_id))
                            .where(Sandbox.consumer_id == principal.consumer_id)
                        )
                        if used is not None and used >= self.job_policy.per_consumer_slots:
                            raise BoxieError(429, "consumer sandbox capacity reached")
                slot = (
                    await session.exec(
                        available.order_by(col(CapacitySlot.slot))
                        .with_for_update(skip_locked=True)
                        .limit(1)
                    )
                ).one_or_none()
                if slot is None:
                    if (
                        principal.consumer_id not in self.job_policy.priority_consumers
                        and not await session.scalar(
                            select(func.count())
                            .select_from(CapacitySlot)
                            .where(CapacitySlot.slot > self.job_policy.reserved_slots)
                        )
                    ):
                        raise BoxieError(503, "every sandbox slot is reserved for other consumers")
                    raise BoxieError(429, "sandbox capacity reached")
                accepted = cast(datetime, await session.scalar(select(func.clock_timestamp())))
                row = Sandbox(
                    id=identifier,
                    consumer_id=principal.consumer_id,
                    idempotency_key=idempotency_key,
                    request_hash=digest,
                    creation_request_id=UUID(current_request_id() or str(uuid4())),
                    spec={**normalized, "policy": asdict(policy)},
                    snapshot=SnapshotWire.from_domain(snapshot).model_dump(mode="json"),
                    reserved_result_bytes=snapshot.limits.output_bytes if spec.is_job else 0,
                    installation_id=self.identity.installation_id,
                    host_id=self.identity.host_id,
                    accepted_at=accepted,
                    absolute_deadline=accepted + timedelta(seconds=policy.max_seconds),
                )
                session.add(row)
                if spec.is_job:
                    session.add(
                        Job(
                            id=identifier,
                            consumer_id=principal.consumer_id,
                            idempotency_key=idempotency_key,
                            request_hash=digest,
                        )
                    )
                await session.flush()
                slot.sandbox_id = identifier
                session.add(SandboxArtifactRef(sandbox_id=identifier, artifact_id=spec.artifact_id))
                if spec.box_id is not None:
                    session.add(BoxRun(sandbox_id=identifier, box_id=spec.box_id))
                await self._enqueue(
                    session, identifier, "start", request_id=row.creation_request_id
                )
            deliver(
                self.diagnostics,
                Transition(
                    event="sandbox.accepted",
                    sandbox_id=identifier,
                    request_id=row.creation_request_id,
                ),
            )
            return identifier
        except TimeoutError:
            raise BoxieError(503, "admission dependency timeout") from None

    async def _check_output_budget(
        self, session: AsyncSession, owner: Principal, requested: int
    ) -> None:
        # Only admission increases a reservation. Hold the shared lock through
        # insertion so concurrent API processes cannot spend the same bytes.
        await keyed_lock(session, "boxie/job-result-reservations")
        reserved = col(Sandbox.reserved_result_bytes)
        total, consumer = (
            await session.exec(
                select(
                    func.coalesce(func.sum(reserved), 0),
                    func.coalesce(
                        func.sum(reserved).filter(col(Sandbox.consumer_id) == owner.consumer_id), 0
                    ),
                ).where(reserved > 0)
            )
        ).one()
        if (
            total + requested > self.job_policy.total_result_bytes
            or consumer + requested > self.job_policy.consumer_result_bytes
        ):
            raise BoxieError(429, "job result storage capacity reached")

    @staticmethod
    async def _enqueue(
        session: AsyncSession,
        identifier: UUID,
        kind: str,
        *,
        request_id: UUID | None,
        key: str | None = None,
    ) -> None:
        # Callers hold the sandbox row/admission lock, serializing the unique key.
        deduplication_key = key or f"{identifier}:{kind}"
        if (
            await session.exec(
                select(Outbox.id).where(Outbox.deduplication_key == deduplication_key)
            )
        ).first() is None:
            session.add(
                Outbox(
                    id=uuid4(),
                    deduplication_key=deduplication_key,
                    sandbox_id=identifier,
                    kind=kind,
                    request_id=request_id,
                )
            )
            # PostgreSQL sends this only when the surrounding transaction commits.
            await session.exec(select(func.pg_notify(COMMANDS_CHANNEL, "")))

    async def get(
        self, principal: Principal, sandbox_id: UUID, *, include_jobs: bool = False
    ) -> SandboxView:
        async with consumer_session(self.sessions) as session:
            row = await session.get(Sandbox, sandbox_id)
            if (
                row is None
                or row.consumer_id != principal.consumer_id
                or (row.spec.get("is_job") and not include_jobs)
            ):
                raise BoxieError(404, "sandbox not found")
            return view(row)

    async def terminate(
        self,
        principal: Principal,
        sandbox_id: UUID,
        reason: TerminationReason,
        *,
        include_jobs: bool = False,
    ) -> SandboxView:
        async with consumer_session(self.sessions) as session:
            row = await self._lock_sandbox(session, principal, sandbox_id)
            if row is None or (row.spec.get("is_job") and not include_jobs):
                raise BoxieError(404, "sandbox not found")
            event = await self._request_stop(session, row, reason)
        if event is not None:
            deliver(self.diagnostics, event)
        return view(row)

    @staticmethod
    async def _lock_sandbox(
        session: AsyncSession, principal: Principal, sandbox_id: UUID
    ) -> Sandbox | None:
        return await session.scalar(
            select(Sandbox)
            .where(Sandbox.id == sandbox_id, Sandbox.consumer_id == principal.consumer_id)
            .with_for_update()
        )

    async def _request_stop(
        self, session: AsyncSession, row: Sandbox, reason: TerminationReason
    ) -> Transition | None:
        if row.cleaned_at is not None or row.desired_stop:
            return None
        was_pending = row.cleanup_pending
        row.reason = row.reason or reason.value
        if row.stop_request_id is None:
            row.stop_request_id = (
                row.creation_request_id
                if row.reason == TerminationReason.PROVISIONING_FAILED.value
                else UUID(current_request_id() or str(uuid4()))
            )
        row.desired_stop = True
        row.state, row.cleanup_pending = "terminating", True
        if not was_pending:
            row.cleanup_pending_since = cast(
                datetime, await session.scalar(select(func.clock_timestamp()))
            )
        await self._enqueue(session, row.id, "stop", request_id=row.stop_request_id)
        return Transition(
            event="termination.requested",
            sandbox_id=row.id,
            reason=row.reason,
            request_id=row.stop_request_id,
        )

    async def load_request(self, sandbox_id: UUID) -> SandboxRequest:
        """Supervisor-side lookup only: spec/snapshot may contain secrets."""
        async with self.sessions() as session:
            row = await session.get(Sandbox, sandbox_id)
            if row is None:
                raise BoxieError(404, "sandbox not found")
            return SandboxRequest(
                sandbox_id,
                Principal(row.consumer_id),
                SupervisorIdentity(row.installation_id, row.host_id),
                row.generation,
                row.supervisor_boot_id,
                SpecWire.model_validate(row.spec).domain(),
                SnapshotWire.model_validate(row.snapshot).domain(),
                row.accepted_at,
                row.absolute_deadline,
                row.desired_stop,
                TerminationReason(row.reason) if row.reason else None,
                SandboxState(row.state),
                row.cleaned_at is not None,
                row.provisioning_outcome == "ready",
            )

    async def bind_supervisor_boot(
        self,
        principal: Principal,
        identity: SupervisorIdentity,
        sandbox_id: UUID,
        generation: int,
        expected_boot: UUID | None,
        boot_id: UUID,
    ) -> bool:
        """Only a trusted current-boot RPC can authorize this fenced transition."""
        async with self.sessions() as session, session.begin():
            row = (
                await session.exec(
                    select_owned_sandbox_for_update(
                        sandbox_id, principal, identity, generation
                    ).where(
                        col(Sandbox.supervisor_boot_id).is_not_distinct_from(expected_boot),
                        col(Sandbox.cleaned_at).is_(None),
                    )
                )
            ).one_or_none()
            if row is None:
                return False
            row.supervisor_boot_id = boot_id
            if expected_boot != boot_id:
                if row.spec.get("is_job"):
                    interrupted = await session.exec(
                        update(Job)
                        .where(
                            col(Job.id) == sandbox_id,
                            col(Job.state).in_(("starting", "running")),
                            col(Job.authorized_boot) != boot_id,
                        )
                        .values(state="outcome_unknown")
                    )
                    if interrupted.rowcount:
                        row.reserved_result_bytes = 0
                await session.exec(
                    delete(SupervisorObservationRecord).where(
                        col(SupervisorObservationRecord.sandbox_id) == sandbox_id
                    )
                )
            return True

    async def record_observation(self, observation: SupervisorObservation) -> bool:
        """Project a fresh authenticated report, releasing only proven absence."""
        item = observation
        async with self.sessions() as session, session.begin():
            row = (
                await session.exec(
                    select_owned_sandbox_for_update(
                        item.sandbox_id, item.principal, item.identity, item.generation
                    ).where(Sandbox.supervisor_boot_id == item.boot_id)
                )
            ).one_or_none()
            if row is None or row.cleaned_at is not None:
                return False
            old = await session.get(SupervisorObservationRecord, item.sandbox_id)
            if old is not None and old.event_version >= item.event_version:
                return False
            prior_ready = old is not None and old.ready_at is not None
            record = SupervisorObservationRecord(
                sandbox_id=item.sandbox_id,
                generation=item.generation,
                boot_id=item.boot_id,
                event_version=item.event_version,
                observed_at=item.observed_at,
                ready_at=item.ready_at,
                last_input_at=item.last_input_at,
                disconnected_at=item.disconnected_at,
                resource_present=item.resource_present,
                removal_confirmed=item.removal_confirmed,
                cleanup_pending=item.cleanup_pending,
                attachment_epoch=item.attachment_epoch,
                absolute_deadline=item.absolute_deadline,
                control_lease_until=item.control_lease_until,
                container_id=item.container_id,
            )
            await session.merge(record)
            row.state = (
                "terminating"
                if row.desired_stop and not item.removal_confirmed
                else item.state.value
            )
            row.reason = row.reason or (item.reason.value if item.reason else None)
            # The supervisor can finish autonomous removal before SQL receives a stop command.
            if not row.desired_stop and row.stop_request_id is None and item.reason is not None:
                row.stop_request_id = (
                    row.creation_request_id
                    if row.reason == TerminationReason.PROVISIONING_FAILED.value
                    else UUID(current_request_id() or str(uuid4()))
                )
            was_pending = row.cleanup_pending
            row.cleanup_pending = not item.removal_confirmed and (
                item.cleanup_pending
                or row.desired_stop
                or item.state.value in ("terminating", "terminated", "failed")
            )
            row.cleaned_at = (
                cast(datetime, await session.scalar(select(func.clock_timestamp())))
                if item.removal_confirmed
                else None
            )
            now = cast(datetime, await session.scalar(select(func.clock_timestamp())))
            if row.cleanup_pending and not was_pending:
                row.cleanup_pending_since = now
            events: list[Transition] = []
            if row.provisioning_outcome is None:
                outcome = (
                    "ready"
                    if item.ready_at is not None or prior_ready
                    else "failed"
                    if item.removal_confirmed and row.reason == "provisioning_failed"
                    else "stopped"
                    if item.removal_confirmed
                    else None
                )
                if outcome is not None:
                    row.provisioning_outcome = outcome
                    duration = None
                    if outcome == "ready":
                        duration = max(0, (now - row.accepted_at).total_seconds())
                    events.append(
                        Transition(
                            event="provisioning.completed",
                            request_id=row.creation_request_id,
                            sandbox_id=item.sandbox_id,
                            outcome=outcome,
                            duration_seconds=duration,
                        )
                    )
                    if outcome == "ready":
                        events.append(
                            Transition(
                                event="sandbox.ready",
                                sandbox_id=item.sandbox_id,
                                request_id=row.creation_request_id,
                            )
                        )
            if item.removal_confirmed:
                if row.spec.get("is_job") and await settle_interrupted(session, row.id):
                    row.reserved_result_bytes = 0
                slot = (
                    await session.exec(
                        select(CapacitySlot).where(CapacitySlot.sandbox_id == item.sandbox_id)
                    )
                ).one_or_none()
                if slot is not None:
                    if self.capacity is not None and slot.slot > self.capacity:
                        await session.delete(slot)
                    else:
                        slot.sandbox_id = None
                reference = await session.get(SandboxArtifactRef, item.sandbox_id)
                if reference is not None:
                    await session.delete(reference)
                await release_box(session, item.sandbox_id)
                events.append(
                    Transition(
                        event="cleanup.completed",
                        sandbox_id=item.sandbox_id,
                        request_id=row.stop_request_id,
                    )
                )
        deliver(self.diagnostics, *events)
        return True

    async def apply_capacity(self) -> None:
        """Match the shared slots to this supervisor's setting. Slots in use go when freed."""
        if self.capacity is None:
            return
        async with self.sessions() as session, session.begin():
            await keyed_lock(session, "boxie/capacity")
            existing = set((await session.exec(select(CapacitySlot.slot))).all())
            session.add_all(
                CapacitySlot(slot=slot)
                for slot in range(1, self.capacity + 1)
                if slot not in existing
            )
            await session.exec(
                delete(CapacitySlot).where(
                    col(CapacitySlot.slot) > self.capacity, col(CapacitySlot.sandbox_id).is_(None)
                )
            )

    async def purge_retained(self) -> int:
        """Purge settled lifecycle data and expired results, keeping permanent job keys."""
        async with self.sessions() as session, session.begin():
            cutoff = func.clock_timestamp() - RETENTION
            # Pending outbox delivery can retain sandbox metadata beyond the
            # result window. It does not need the consumer's output bytes.
            expired_results = (
                (
                    await session.exec(
                        delete(JobResult)
                        .where(
                            col(JobResult.sandbox_id).in_(
                                select(JobResult.sandbox_id)
                                .join(Sandbox)
                                .where(col(Sandbox.cleaned_at) <= cutoff)
                                .limit(1000)
                            )
                        )
                        .returning(col(JobResult.sandbox_id))
                    )
                )
                .scalars()
                .all()
            )
            if expired_results:
                await session.exec(
                    update(Sandbox)
                    .where(col(Sandbox.id).in_(expired_results))
                    .values(reserved_result_bytes=0)
                )
            await session.exec(delete(Outbox).where(col(Outbox.delivered_at) < cutoff))
            rows = (
                await session.exec(
                    select(Sandbox)
                    .where(
                        col(Sandbox.cleaned_at) < cutoff,
                        col(Sandbox.cleanup_pending).is_(False),
                        ~select(SandboxArtifactRef)
                        .where(SandboxArtifactRef.sandbox_id == Sandbox.id)
                        .exists(),
                        ~select(CapacitySlot).where(CapacitySlot.sandbox_id == Sandbox.id).exists(),
                        ~select(Outbox).where(Outbox.sandbox_id == Sandbox.id).exists(),
                    )
                    .with_for_update(skip_locked=True)
                    .limit(1000)
                )
            ).all()
            for row in rows:
                observation = await session.get(SupervisorObservationRecord, row.id)
                if observation:
                    await session.delete(observation)
                    await session.flush()
                await session.delete(row)
        return max(len(rows), len(expired_results))
