"""The single start authorization and completion receipt for an admitted job."""

from base64 import b64encode
from datetime import timedelta
from typing import cast
from uuid import UUID

from sqlalchemy import case, delete, func, or_, update
from sqlalchemy.orm import QueryableAttribute, defer
from sqlmodel import col, select
from sqlmodel.ext.asyncio.session import AsyncSession
from sqlmodel.sql.expression import SelectOfScalar

from boxie.contracts.jobs import ChangeKind, ChangeView, JobResultView, JobState, JobView
from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import EnsureRequest, SandboxRef
from boxie.domain.models import Principal
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import Job, JobResult, Sandbox, SupervisorObservationRecord

RETENTION = timedelta(days=7)


CHANGE_KINDS = {"A": ChangeKind.ADDED, "M": ChangeKind.MODIFIED, "D": ChangeKind.DELETED}


def _changes(stored: bytes | None) -> list[ChangeView] | None:
    if stored is None:
        return None
    entries = [entry.decode(errors="backslashreplace") for entry in stored.split(b"\0")[:-1]]
    return sorted(
        (ChangeView(kind=CHANGE_KINDS[entry[0]], path=entry[1:]) for entry in entries),
        key=lambda change: (change.path, change.kind == ChangeKind.ADDED),
    )


async def job_view(session: AsyncSession, owner: Principal, identifier: UUID) -> JobView:
    state = await session.scalar(
        select(Job.state).where(Job.id == identifier, Job.consumer_id == owner.consumer_id)
    )
    if state is None:
        raise BoxieError(404, "job not found")
    return JobView(id=identifier, state=JobState(state))


async def _retained[Row](
    session: AsyncSession, owner: Principal, identifier: UUID, query: SelectOfScalar[Row]
) -> Row:
    view = await job_view(session, owner, identifier)
    if view.state not in (JobState.SUCCEEDED, JobState.FAILED):
        raise BoxieError(409, "job has no committed result")
    row = (
        await session.exec(
            query.join(Sandbox).where(
                JobResult.sandbox_id == identifier,
                or_(
                    col(Sandbox.cleaned_at).is_(None),
                    Sandbox.cleaned_at > func.clock_timestamp() - RETENTION,
                ),
            )
        )
    ).one_or_none()
    if row is None:
        raise BoxieError(410, "job result expired")
    return row


async def job_result(session: AsyncSession, owner: Principal, identifier: UUID) -> JobResultView:
    files = cast(QueryableAttribute[bytes | None], JobResult.files)
    query = select(JobResult).options(defer(files))
    row = await _retained(session, owner, identifier, query)
    files_bytes = await session.scalar(
        select(func.octet_length(JobResult.files)).where(JobResult.sandbox_id == identifier)
    )
    return JobResultView(
        exit_code=row.exit_code,
        stdout_base64=b64encode(row.stdout).decode("ascii"),
        stderr_base64=b64encode(row.stderr).decode("ascii"),
        truncated=row.truncated,
        files_bytes=files_bytes or 0,
        files_omitted=row.files_omitted,
        changes=_changes(row.changes),
        changes_omitted=row.changes_omitted,
    )


async def job_files(session: AsyncSession, owner: Principal, identifier: UUID) -> bytes:
    row = await _retained(session, owner, identifier, select(JobResult))
    if row.files is None:
        raise BoxieError(404, "job saved no files")
    return row.files


async def settle_interrupted(session: AsyncSession, identifier: UUID) -> bool:
    # A completion transaction may have committed despite a lost acknowledgement.
    interrupted = await session.exec(
        update(Job)
        .where(col(Job.id) == identifier, col(Job.state).in_(("queued", "starting", "running")))
        .values(state=case((col(Job.state) == "queued", "not_started"), else_="outcome_unknown"))
    )
    return interrupted.rowcount == 1


class JobReceipts:
    def __init__(self, sessions: SessionFactory) -> None:
        self.sessions = sessions

    async def authorize(self, request: EnsureRequest, boot: UUID) -> bool:
        # Commit separately from Docker I/O. A caller losing this commit's ACK
        # has no permission to launch. No transition ever returns to queued.
        async with self.sessions.begin() as session:
            live = (
                select(Sandbox.id)
                .where(
                    Sandbox.id == request.ref.id,
                    Sandbox.generation == request.ref.generation,
                    Sandbox.supervisor_boot_id == boot,
                    col(Sandbox.desired_stop).is_(False),
                    col(Sandbox.cleaned_at).is_(None),
                    Sandbox.absolute_deadline > func.clock_timestamp(),
                )
                .exists()
            )
            claim = await session.exec(
                update(Job)
                .where(
                    col(Job.id) == request.ref.id,
                    col(Job.consumer_id) == request.principal.consumer_id,
                    col(Job.state) == "queued",
                    live,
                )
                .values(state="starting", authorized_boot=boot)
            )
            return claim.rowcount == 1

    async def started(self, identifier: UUID, boot: UUID) -> None:
        async with self.sessions.begin() as session:
            await session.exec(
                update(Job)
                .where(
                    col(Job.id) == identifier,
                    col(Job.authorized_boot) == boot,
                    col(Job.state) == "starting",
                )
                .values(state="running")
            )

    async def adopt(self, ref: SandboxRef, boot: UUID) -> bool:
        """Move a job that Docker already started to the supervisor holding the owner lock."""
        async with self.sessions.begin() as session:
            current = await session.scalar(
                select(Sandbox)
                .where(
                    Sandbox.id == ref.id,
                    Sandbox.generation == ref.generation,
                    col(Sandbox.desired_stop).is_(False),
                    col(Sandbox.cleaned_at).is_(None),
                )
                .with_for_update()
            )
            if current is None:
                return False
            adopted = await session.exec(
                update(Job)
                .where(col(Job.id) == ref.id, col(Job.state).in_(("starting", "running")))
                .values(state="running", authorized_boot=boot)
            )
            if adopted.rowcount != 1:
                return False
            current.supervisor_boot_id = boot
            await session.exec(
                delete(SupervisorObservationRecord).where(
                    col(SupervisorObservationRecord.sandbox_id) == ref.id
                )
            )
            return True

    async def complete(self, boot: UUID, result: JobResult) -> None:
        async with self.sessions.begin() as session:
            # Acquire locks in the same order as cleanup and boot handover.
            current = await session.scalar(
                select(Sandbox)
                .where(
                    Sandbox.id == result.sandbox_id,
                    Sandbox.supervisor_boot_id == boot,
                    col(Sandbox.cleaned_at).is_(None),
                )
                .with_for_update()
            )
            if current is None:
                raise BoxieError(409, "job attempt no longer owns completion")
            published = await session.exec(
                update(Job)
                .where(
                    col(Job.id) == result.sandbox_id,
                    col(Job.authorized_boot) == boot,
                    col(Job.state) == "running",
                )
                .values(state="succeeded" if result.exit_code == 0 else "failed")
            )
            if published.rowcount != 1:
                raise BoxieError(409, "job attempt no longer owns completion")
            size = sum(
                len(part or b"")
                for part in (result.stdout, result.stderr, result.files, result.changes)
            )
            if size > current.reserved_result_bytes:
                raise BoxieError(409, "job result exceeds its reservation")
            current.reserved_result_bytes = size
            session.add(result)
