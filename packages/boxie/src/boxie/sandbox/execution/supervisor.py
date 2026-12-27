"""Fenced execution of SQL admissions; PostgreSQL owns all reservations."""

import asyncio
import logging
from collections.abc import Awaitable, Callable
from contextlib import AbstractAsyncContextManager, nullcontext
from datetime import datetime, timedelta
from pathlib import Path
from typing import TYPE_CHECKING, Any, Literal, Protocol
from uuid import UUID, uuid4

from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import (
    EnsureRequest,
    SandboxRef,
    StartGuard,
    SupervisorObservation,
)
from boxie.domain.models import (
    LifetimePolicy,
    Principal,
    ProfileSnapshot,
    SandboxSpec,
    SandboxState,
    SupervisorIdentity,
    TerminationReason,
)
from boxie.domain.policy import validate_policy
from boxie.observability.events import DiagnosticSink, Transition, deliver, emit
from boxie.observability.telemetry.context import bind_context, request_context
from boxie.sandbox.docker import ContainerInfo, ExecutionDocker
from boxie.sandbox.execution.journal import ExecutionJournal, ExecutionRecord
from boxie.sandbox.execution.reconcile import (
    discard_queued_container,
    owned_container,
    reconcile_removal,
)
from boxie.sandbox.execution.retention import MAX_RECORDS, compact
from boxie.sandbox.execution.safety import ExecutionSafety
from boxie.sandbox.execution.sandbox import Deadlines, SandboxExecution, TerminalSession
from boxie.sandbox.profiles import ProfileRegistry

if TYPE_CHECKING:
    from boxie.sandbox.execution.boxes import BoxWorkspaces
    from boxie.sandbox.execution.job import JobRunner

logger = logging.getLogger(__name__)

COLLECTION_SECONDS = 90
FINAL = {SandboxState.TERMINATED, SandboxState.FAILED}
ArtifactPath = Callable[[Principal, UUID], Awaitable[Path]]


class ExecutionConfig(Protocol):
    """Execution settings supplied by composition; transport credentials stay outside."""

    @property
    def data_dir(self) -> Path: ...
    @property
    def profiles_file(self) -> Path: ...
    @property
    def identity(self) -> SupervisorIdentity: ...
    @property
    def policy_maximum(self) -> LifetimePolicy: ...
    @property
    def docker_timeout(self) -> float: ...
    @property
    def sweep_seconds(self) -> float: ...
    @property
    def container_runtime(self) -> str: ...


class Supervisor:
    def __init__(
        self,
        config: ExecutionConfig,
        docker: ExecutionDocker,
        artifact_path: ArtifactPath,
        guard: StartGuard,
        clock: Callable[[], datetime],
        monotonic: Callable[[], float],
        *,
        jobs: JobRunner | None = None,
        boxes: BoxWorkspaces | None = None,
        diagnostics: DiagnosticSink = emit,
    ) -> None:
        self.config, self.docker, self.artifact_path, self.guard = (
            config,
            docker,
            artifact_path,
            guard,
        )
        self.clock, self.monotonic, self.boot_id = clock, monotonic, uuid4()
        self.diagnostics = diagnostics
        self.jobs, self.boxes = jobs, boxes
        self.profiles = ProfileRegistry(config.profiles_file, config.data_dir / "profiles")
        self.journal = ExecutionJournal(config.data_dir / "execution.json", config.identity)
        self.records = self.journal.records
        self.admission_lock = asyncio.Lock()
        self.executions = {
            key: SandboxExecution(self, record, persisted_version=record.event_version)
            for key, record in self.records.items()
        }
        self._input_flush_at: float | None = None
        self.sweeper: asyncio.Task[None] | None = None
        self.safety = ExecutionSafety(self)
        self.stopping = False
        self.observer: Callable[[SupervisorObservation], Awaitable[None]] | None = None
        self._journal_healthy = True

    async def resolve_admission(self, spec: SandboxSpec) -> tuple[ProfileSnapshot, LifetimePolicy]:
        policy = self.config.policy_maximum if spec.is_job else spec.policy
        validate_policy(policy, self.config.policy_maximum)
        return self.profiles.resolve_profile(
            spec.profile_id, spec.command, spec.env, job=spec.is_job
        ), policy

    def workspace(
        self, request: EnsureRequest
    ) -> AbstractAsyncContextManager[list[dict[str, Any]] | None]:
        if request.spec.box_id is None:
            return nullcontext()
        if self.boxes is None:
            raise RuntimeError("saved boxes unavailable")
        return self.boxes.attached(request)

    def _record(self, ref: SandboxRef) -> ExecutionRecord:
        record = self.records.get(ref.id)
        if record is None or record.generation != ref.generation:
            raise BoxieError(404, "sandbox generation not found")
        return record

    def _lock(self, ref: SandboxRef) -> asyncio.Lock:
        self._record(ref)
        return self.executions[ref.id].lock

    @property
    def reconciliation_failed(self) -> bool:
        return any(execution.reconciliation_failed for execution in self.executions.values())

    def terminal_ref(self, principal: Principal, identifier: UUID) -> SandboxRef:
        record = self.records.get(identifier)
        if record is None or record.consumer_id != principal.consumer_id:
            raise BoxieError(404, "execution not found")
        if record.open_terminal and record.boot_id != self.boot_id:
            raise BoxieError(503, "terminal recovery pending")
        if record.state != SandboxState.READY or self.executions[identifier].terminal is None:
            raise BoxieError(409, "terminal unavailable")
        return record.ref

    def terminal_session(self, ref: SandboxRef) -> TerminalSession:
        self._record(ref)
        return TerminalSession(self.executions[ref.id])

    @property
    def execution_ready(self) -> bool:
        """Local execution readiness, not Docker/SQL/control-plane availability.

        False after an observed journal or reconciliation failure, until a full
        journal flush and successful per-record retries establish recovery.
        Task 3 must include this signal in its authenticated readiness response.
        """
        return (
            not self.stopping
            and self._journal_healthy
            and not self.reconciliation_failed
            and len(self.records) < MAX_RECORDS
        )

    def _save(self) -> None:
        try:
            self.journal.save()
        except Exception:
            if self._journal_healthy:
                logger.error("execution journal persistence failed; new execution disabled")
            self._journal_healthy = False
            raise
        if not self._journal_healthy:
            logger.info("execution journal persistence recovered")
        self._journal_healthy = True
        self._input_flush_at = None
        for key, record in self.records.items():
            self.executions[key].persisted_version = record.event_version

    def _changed(self, record: ExecutionRecord) -> None:
        record.event_version += 1
        self._save()

    def _observation(self, record: ExecutionRecord) -> SupervisorObservation:
        return SupervisorObservation(
            record.id,
            Principal(record.consumer_id),
            self.config.identity,
            record.generation,
            self.boot_id,
            record.event_version,
            self.clock(),
            record.state,
            record.container_id is not None,
            record.removal_confirmed,
            record.cleanup_pending,
            record.reason,
            record.ready_at,
            record.last_input_at,
            record.disconnected_at,
            record.attachment_epoch,
            record.absolute_deadline,
            record.control_lease_until,
            record.container_id,
        )

    async def publish(self, ref: SandboxRef) -> None:
        if self.observer is not None:
            try:
                async with asyncio.timeout(5):
                    await self.observer(await self.inspect(ref))
            except Exception:
                pass  # The next inspection repairs a lost live notification.

    async def inspect(self, ref: SandboxRef) -> SupervisorObservation:
        async with self._lock(ref):
            return self._observation(self._record(ref))

    async def initialize(
        self, request: EnsureRequest, *, cleanup: bool = False
    ) -> SupervisorObservation:
        """Own a sandbox. Cleanup works without the approvals, which can be lost with a host."""
        if request.identity != self.config.identity:
            raise BoxieError(404, "supervisor identity not found")
        if not cleanup:
            # Job admission pins the operator policy in SQL, including across later config changes.
            validate_policy(
                request.spec.policy, None if request.spec.is_job else self.config.policy_maximum
            )
            self.profiles.validate_snapshot(request.profile_snapshot)
        snapshot, spec = request.profile_snapshot, request.spec
        if (snapshot.profile_id, snapshot.command, snapshot.env) != (
            spec.profile_id,
            spec.command,
            spec.env,
        ):
            raise BoxieError(422, "snapshot and request differ")
        if (
            request.accepted_at.tzinfo is None
            or request.absolute_deadline.tzinfo is None
            or request.absolute_deadline
            != request.accepted_at + timedelta(seconds=spec.policy.max_seconds)
        ):
            raise BoxieError(422, "invalid admitted deadline")
        async with self.admission_lock:
            old = self.records.get(request.ref.id)
            if old:
                if old.request() != request:
                    raise BoxieError(409, "immutable execution request differs")
                return self._observation(old)
            mode = await self.guard.initialization(request, self.boot_id)
            if mode is None:
                raise BoxieError(409, "committed admission unavailable")
            if cleanup and mode == "execute":
                raise BoxieError(409, "stop must be committed to SQL before removal")
            # Existing cleanup keeps progressing; only new identities consume headroom.
            limit = MAX_RECORDS if mode == "execute" else MAX_RECORDS + 8
            if (
                self.stopping
                or not self._journal_healthy
                or (mode == "execute" and self.reconciliation_failed)
                or len(self.records) >= limit
            ):
                raise BoxieError(503, "supervisor execution unavailable")
            now = self.clock()
            record = ExecutionRecord.create(request, self.boot_id, now + timedelta(seconds=90))
            if mode != "execute":
                record.state = SandboxState.TERMINATING
                record.cleanup_pending = True
                record.reason = mode
            self.records[record.id] = record
            self.executions[record.id] = SandboxExecution(
                self,
                record,
                deadlines=Deadlines(
                    self.monotonic() + max(0, (request.absolute_deadline - now).total_seconds()),
                    self.monotonic() + 90,
                ),
            )
            try:
                self._save()
            except Exception:
                # The atomic replacement may have succeeded before fsync failed.
                # Keep the identity fenced and retry cleanup, never start this request.
                record.state = SandboxState.TERMINATING
                record.cleanup_pending = True
                record.reason = TerminationReason.PROVISIONING_FAILED
                self.executions[record.id].safety_required = True
                record.event_version += 1
                raise BoxieError(503, "supervisor execution unavailable") from None
            return self._observation(record)

    async def ensure_ready(self, request: EnsureRequest) -> SupervisorObservation:
        await self.initialize(request)
        execution = self.executions[request.ref.id]
        async with execution.provision_lock:
            record = execution.record
            if record.state == SandboxState.READY or record.state in FINAL:
                return await self.inspect(request.ref)
            pending = execution.create
            if pending is not None and not pending.done():
                # A timed-out or cancelled call does not cancel a Docker create.
                await asyncio.shield(pending)
            execution.activity = asyncio.current_task()
            try:
                if record.cleanup_pending:
                    await self._cleanup(record)
                else:
                    if record.discarding_container:
                        async with asyncio.timeout(self.config.docker_timeout):
                            if not await discard_queued_container(
                                self.docker, record, self._changed
                            ):
                                raise BoxieError(503, "job container removal pending")
                    await execution.provision()
                    if record.discarding_container:
                        raise BoxieError(503, "job container removal pending")
                    if record.queued_job and record.creation_uncertain:
                        raise BoxieError(503, "job container creation pending")
            finally:
                execution.activity = None
            return await self.inspect(request.ref)

    def _expiry(self, record: ExecutionRecord) -> TerminationReason | None:
        timers = self.executions[record.id].deadlines
        if timers is None:
            return TerminationReason.SUPERVISOR_RESTART
        choices = [
            (timers.absolute, TerminationReason.EXPIRED),
            (timers.lease, TerminationReason.CONTROL_PLANE_LOST),
        ]
        if timers.idle is not None:
            choices.append((timers.idle, TerminationReason.IDLE))
        if timers.disconnect is not None:
            choices.append((timers.disconnect, TerminationReason.DISCONNECTED))
        deadline, reason = min(choices, key=lambda item: item[0])
        return reason if self.monotonic() >= deadline else None

    def _live(self, record: ExecutionRecord) -> bool:
        return (
            not self.stopping
            and self._journal_healthy
            and not self.reconciliation_failed
            and record.boot_id == self.boot_id
            and record.state not in FINAL | {SandboxState.TERMINATING}
            and self._expiry(record) is None
        )

    async def _ready(self, record: ExecutionRecord) -> bool:
        async with self._lock(record.ref):
            if not self._live(record):
                return False
            now = self.clock()
            record.state, record.ready_at = SandboxState.READY, now
            if not record.spec.is_job:
                record.disconnected_at = now
                timers = self.executions[record.id].timers
                timers.idle = self.monotonic() + record.spec.policy.idle_seconds
                timers.disconnect = self.monotonic() + record.spec.policy.disconnect_seconds
            self._changed(record)
            return True

    def _stop(self, record: ExecutionRecord, reason: TerminationReason) -> None:
        if record.state in FINAL:
            return
        record.state, record.cleanup_pending = SandboxState.TERMINATING, True
        record.reason = record.reason or reason
        record.attached = False
        try:
            self._changed(record)
        except Exception:
            # A full disk must not defeat expiry. The prior execution/create intent
            # is already saved in the journal; retain the in-memory stop latch and
            # attempt only ownership-checked removal. Confirmation requires a final save.
            self.executions[record.id].safety_required = True

    async def remove(self, ref: SandboxRef, reason: TerminationReason) -> SupervisorObservation:
        async with self._lock(ref):
            record = self._record(ref)
            self._stop(record, reason)
        await self._cleanup(record)
        await self.publish(ref)
        return await self.inspect(ref)

    async def _cleanup(self, record: ExecutionRecord) -> None:
        async with self.executions[record.id].cleanup_lock:
            if record.state in FINAL:
                return
            execution = self.executions[record.id]
            if execution.job_task is not None and execution.job_task is not asyncio.current_task():
                execution.job_task.cancel()
                await asyncio.gather(execution.job_task, return_exceptions=True)
            terminal, execution.terminal = execution.terminal, None
            if terminal:
                if terminal.reader:
                    execution.terminal_reader = terminal.reader
                try:
                    async with asyncio.timeout(self.config.docker_timeout):
                        await terminal.close()
                except Exception:
                    pass
            create = execution.create
            started = self.monotonic()
            try:
                await reconcile_removal(
                    self.docker,
                    record,
                    self._save,
                    self.config.docker_timeout,
                    create is not None and not create.done(),
                )
            except Exception:
                if self._journal_healthy:
                    raise
                # Physical deletion may have succeeded, but the failed final save
                # leaves a pending, unconfirmed record for autonomous retry.
            finally:
                if not record.removal_confirmed:
                    deliver(
                        self.diagnostics,
                        Transition(
                            event="cleanup.failed",
                            sandbox_id=record.id,
                            outcome="pending",
                            reason="delete_unconfirmed",
                            duration_seconds=max(0, self.monotonic() - started),
                        ),
                    )

    async def renew_control_lease(self, ref: SandboxRef, boot_id: UUID) -> SupervisorObservation:
        async with self._lock(ref):
            record = self._record(ref)
            if boot_id != self.boot_id or not self._live(record):
                raise BoxieError(409, "control lease fence expired")
            self.executions[ref.id].timers.lease = self.monotonic() + 90
            record.control_lease_until = self.clock() + timedelta(seconds=90)
            self._changed(record)
            return self._observation(record)

    def _attachment(self, record: ExecutionRecord, epoch: int | None = None) -> None:
        if (
            record.state != SandboxState.READY
            or not self._live(record)
            or (epoch is not None and (epoch != record.attachment_epoch or not record.attached))
        ):
            raise BoxieError(409, "terminal attachment is unavailable")

    async def attach(
        self, ref: SandboxRef, *, attachment_order: int, resume_after: int | None = None
    ) -> int:
        # Transport calls this only AFTER websocket.accept succeeds.
        async with self._lock(ref):
            record = self._record(ref)
            self._attachment(record)
            if not record.attachment_order < attachment_order <= 2**53 - 1:
                raise BoxieError(409, "terminal attachment order superseded")
            if resume_after is not None:
                self.executions[ref.id].pty.replay.after(resume_after)
            record.attachment_order = attachment_order
            record.attachment_epoch += 1
            record.attached, record.disconnected_at = True, None
            self.executions[ref.id].timers.disconnect = None
            self._changed(record)
            epoch = record.attachment_epoch
        deliver(self.diagnostics, Transition(event="terminal.attached", sandbox_id=record.id))
        await self.publish(ref)
        return epoch

    async def check_attachment(
        self, ref: SandboxRef, epoch: int, *, allow_ended: bool = False
    ) -> None:
        async with self._lock(ref):
            record = self._record(ref)
            if epoch != record.attachment_epoch:
                raise BoxieError(409, "terminal attachment superseded")
            if not allow_ended or record.state == SandboxState.READY:
                self._attachment(record, epoch)

    async def detach(self, ref: SandboxRef, epoch: int) -> None:
        detached = False
        async with self._lock(ref):
            record = self._record(ref)
            if (
                record.state == SandboxState.READY
                and epoch == record.attachment_epoch
                and record.attached
            ):
                record.attached = False
                record.disconnected_at = self.clock()
                self.executions[ref.id].timers.disconnect = (
                    self.monotonic() + record.spec.policy.disconnect_seconds
                )
                self._changed(record)
                detached = True
        if detached:
            deliver(self.diagnostics, Transition(event="terminal.detached", sandbox_id=record.id))
        await self.publish(ref)

    async def write(
        self,
        ref: SandboxRef,
        epoch: int,
        data: bytes,
        *,
        source: Literal["user", "terminal"] = "user",
    ) -> None:
        if not data or len(data) > 65536:
            raise BoxieError(422, "invalid terminal input")
        async with self._lock(ref):
            record = self._record(ref)
            self._attachment(record, epoch)
            async with asyncio.timeout(self.config.docker_timeout):
                await self.executions[ref.id].pty.stream.write(data)
            if source == "user" and self._live(record):
                self.executions[ref.id].timers.idle = (
                    self.monotonic() + record.spec.policy.idle_seconds
                )
                record.last_input_at = self.clock()
                record.event_version += 1
                if self._input_flush_at is None:
                    self._input_flush_at = self.monotonic() + 1

    async def resize(self, ref: SandboxRef, epoch: int, columns: int, rows: int) -> None:
        if not 1 <= columns <= 500 or not 1 <= rows <= 300:
            raise BoxieError(422, "invalid terminal size")
        async with self._lock(ref):
            self._attachment(self._record(ref), epoch)
            async with asyncio.timeout(self.config.docker_timeout):
                await self.executions[ref.id].pty.resize(columns, rows)

    async def _reconcile_one(self, record: ExecutionRecord) -> None:
        async with self._lock(record.ref):
            if record.state in FINAL:
                return
            reason = record.reason if record.cleanup_pending else self._expiry(record)
            if reason:
                self._stop(record, reason)
        if reason:
            await self._cleanup(record)

    async def _supervised_reconcile(self, record: ExecutionRecord) -> None:
        attempted = record.state not in FINAL and (
            record.cleanup_pending or self._expiry(record) is not None
        )
        try:
            await self._reconcile_one(record)
        except Exception:
            if not self.executions[record.id].reconciliation_failed:
                logger.error("sandbox reconciliation failed; retry pending: %s", record.id)
            self.executions[record.id].reconciliation_failed = True
        else:
            self.executions[record.id].reconciliation_failed = False
        if attempted:
            deliver(
                self.diagnostics,
                Transition(
                    event="reconciliation.completed",
                    sandbox_id=record.id,
                    outcome="confirmed" if record.removal_confirmed else "pending",
                ),
            )

    async def _autonomous_reconcile(self, record: ExecutionRecord) -> None:
        with request_context(str(uuid4())), bind_context(sandbox_id=str(record.id)):
            await self._supervised_reconcile(record)

    async def reconcile(self) -> None:
        await asyncio.gather(
            *(self._autonomous_reconcile(record) for record in list(self.records.values()))
        )

    def _adopt(self, record: ExecutionRecord) -> None:
        record.container_boot_id = record.container_boot_id or record.boot_id
        record.boot_id = self.boot_id

    def _allow_collection(self, execution: SandboxExecution) -> None:
        """Keep a job that may have finished unwatched until its result can be read."""
        execution.timers.absolute = max(
            execution.timers.absolute, self.monotonic() + COLLECTION_SECONDS
        )

    def collecting(self, identifier: UUID) -> bool:
        """Whether a job may still publish its result within the local deadlines."""
        execution = self.executions.get(identifier)
        return (
            execution is not None
            and execution.job_task is not None
            and not execution.job_task.done()
            and self._expiry(execution.record) is None
        )

    async def recover(self, identifier: UUID) -> bool:
        """Take over what an earlier supervisor left running. Never start it again."""

        def recoverable(record: ExecutionRecord) -> bool:
            return record.outlives_supervisor and record.boot_id != self.boot_id

        execution = self.executions.get(identifier)
        if execution is None or not recoverable(execution.record):
            return False
        async with execution.provision_lock:
            record = execution.record
            if not recoverable(record):
                return False
            async with asyncio.timeout(self.config.docker_timeout):
                info = await owned_container(self.docker, record)
            expired = self._expiry(record)
            if self.clock() >= record.absolute_deadline:
                expired = expired or TerminationReason.EXPIRED
            if info is not None and info.running and expired:
                await self.remove(record.ref, expired)
                return False
            if record.open_terminal:
                return await self._rejoin(execution, info)
            adopted = False
            if self.jobs and info and info.started and info.capture_ready:
                async with asyncio.timeout(self.config.docker_timeout):
                    adopted = await self.jobs.receipts.adopt(record.ref, self.boot_id)
            if self.jobs is None or info is None or not adopted:
                await self.remove(record.ref, TerminationReason.SUPERVISOR_RESTART)
                return False
            async with execution.lock:
                if not recoverable(record):
                    # A deadline ended the job while the receipt was being adopted.
                    return False
                if not info.running:
                    self._allow_collection(execution)
                self._adopt(record)
                record.container_id = info.id
                record.state = SandboxState.READY
                record.ready_at = record.ready_at or self.clock()
                # Collect even if the journal cannot be written: a retry sees this boot as owner.
                self.jobs.collect(execution, info.id)
                self._changed(record)
        logger.info("job recovered after supervisor restart: %s", identifier)
        return True

    async def _rejoin(self, execution: SandboxExecution, info: ContainerInfo | None) -> bool:
        record = execution.record
        if info is None or not info.running or not info.terminal_ready:
            ended = info is not None and info.terminal_ready
            await self.remove(
                record.ref,
                TerminationReason.EXITED if ended else TerminationReason.SUPERVISOR_RESTART,
            )
            return False
        async with asyncio.timeout(self.config.docker_timeout):
            terminal = execution.hold(await self.docker.attach(info.id))
        try:
            await terminal.start()
            async with asyncio.timeout(self.config.docker_timeout):
                adopted = await self.guard.adopt_terminal(record.request(), self.boot_id)
            if not adopted:
                await self.remove(record.ref, TerminationReason.SUPERVISOR_RESTART)
                return False
            async with execution.lock:
                if not record.open_terminal:
                    # A deadline or the shell ended the terminal during the takeover.
                    return False
                self._adopt(record)
                record.container_id = info.id
                record.attached, record.disconnected_at = False, self.clock()
                self._restore_user_deadlines(record)
                execution.terminal = terminal
                self._changed(record)
        finally:
            if execution.terminal is not terminal:
                await terminal.release()
                if record.cleanup_pending:
                    # Releasing may have interrupted the reader while it removed the sandbox.
                    execution.safety_required = True
        logger.info("terminal recovered after supervisor restart: %s", record.id)
        return True

    async def _recover_on_start(self, identifier: UUID) -> None:
        try:
            await self.recover(identifier)
        except Exception:
            # The dispatcher repeats this before they take over the SQL fence.
            execution = self.executions[identifier]
            if execution.record.spec.is_job:
                self._allow_collection(execution)
            logger.warning("sandbox recovery failed; retry pending: %s", identifier)

    async def start(self) -> None:
        for record in self.records.values():
            left_open = record.open_terminal and record.boot_id != self.boot_id
            if record.queued_job or record.started_job or left_open:
                now = self.monotonic()
                self.executions[record.id].deadlines = Deadlines(
                    now + (record.absolute_deadline - self.clock()).total_seconds(), now + 90
                )
            if record.queued_job:
                # Even if SQL already committed authorization, a redelivery must
                # acquire it again before start and will fail closed in that case.
                self._adopt(record)
        await asyncio.gather(*(self._recover_on_start(key) for key in list(self.records)))
        # Missing process-local deadlines identify previous-boot sessions. Their
        # stop/save is supervised too, so a startup write fault remains retryable.
        await self.safety.inspect()
        self.safety.start()
        self.sweeper = self.safety.task

    def _restore_user_deadlines(self, record: ExecutionRecord) -> None:
        """Nobody could type or reconnect during the outage, so allow a full reconnect grace."""
        policy, now = record.spec.policy, self.monotonic()
        active = max(filter(None, (record.ready_at, record.last_input_at)), default=self.clock())
        unused = policy.idle_seconds - (self.clock() - active).total_seconds()
        timers = self.executions[record.id].timers
        timers.disconnect = now + policy.disconnect_seconds
        timers.idle = now + max(unused, policy.disconnect_seconds)

    async def compact(self) -> None:
        await compact(self)

    async def _discard_on_shutdown(self, record: ExecutionRecord) -> None:
        try:
            async with asyncio.timeout(self.config.docker_timeout):
                if await discard_queued_container(self.docker, record, self._changed):
                    return
        except Exception:
            pass
        logger.warning("sandbox reconciliation failed; retry pending: %s", record.id)

    async def close(self) -> None:
        self.stopping = True
        for execution in self.executions.values():
            job = execution.record.queued_job or execution.record.started_job
            if job and execution.activity is not None:
                execution.activity.cancel()
        if self.sweeper:
            self.sweeper.cancel()
            await asyncio.gather(self.sweeper, return_exceptions=True)
        # A started job outlives this process. The next supervisor reads its whole log.
        collectors = [
            execution.job_task
            for execution in self.executions.values()
            if execution.record.started_job and execution.job_task is not None
        ]
        for collector in collectors:
            collector.cancel()
        await asyncio.gather(*collectors, return_exceptions=True)
        # An open terminal also outlives it, with its output retained in the sandbox.
        await asyncio.gather(
            *(
                execution.terminal.release()
                for execution in self.executions.values()
                if execution.record.open_terminal and execution.terminal is not None
            ),
            return_exceptions=True,
        )
        await asyncio.gather(
            *(
                self.remove(r.ref, TerminationReason.SUPERVISOR_SHUTDOWN)
                for r in list(self.records.values())
                if r.state not in FINAL and not r.queued_job and not r.outlives_supervisor
            )
        )
        for worker in (r.activity for r in self.executions.values() if r.activity is not None):
            worker.cancel()
        # Cancelling transport does not prove a daemon operation aborted: journal remains pending.
        for create in (r.create for r in self.executions.values() if r.create is not None):
            create.cancel()
        await asyncio.gather(
            *(
                task
                for execution in self.executions.values()
                for task in (execution.activity, execution.create, execution.reconciliation)
                if task is not None
            ),
            return_exceptions=True,
        )
        await asyncio.gather(
            *(
                self._discard_on_shutdown(record)
                for record in self.records.values()
                if record.queued_job
            )
        )
        await self.docker.close()
