"""SQL ownership of saved boxes: who may use one, how much they reserve and when they end."""

import json
import secrets
from datetime import datetime, timedelta
from typing import cast
from uuid import UUID, uuid4

from sqlalchemy import delete, func, or_, update
from sqlmodel import col, select
from sqlmodel.ext.asyncio.session import AsyncSession

from boxie.application.admission import BoxPolicy
from boxie.contracts.boxes import BoxView
from boxie.domain.errors import BoxieError
from boxie.domain.models import Principal
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import MAX_DEVICE, MIN_DEVICE, Box, BoxCopy, BoxRun
from boxie.persistence.session import consumer_session, keyed_lock


def _view(box: Box, run: UUID | None) -> BoxView:
    return BoxView(
        id=box.id,
        workspace_bytes=box.workspace_bytes,
        created_at=box.created_at,
        last_used_at=box.last_used_at,
        run_id=run,
        backed_up_at=box.backed_up_at,
        restored_from=box.restored_from,
    )


async def _lock_box(session: AsyncSession, owner: Principal, identifier: UUID) -> Box:
    box = await session.scalar(select(Box).where(Box.id == identifier).with_for_update())
    if box is None or box.consumer_id != owner.consumer_id:
        raise BoxieError(404, "box not found")
    return box


async def _in_use(session: AsyncSession, identifier: UUID) -> bool:
    return (
        await session.scalar(select(BoxRun.sandbox_id).where(BoxRun.box_id == identifier))
    ) is not None


async def reserve_box(session: AsyncSession, owner: Principal, identifier: UUID) -> Box:
    """Hold the box row through admission, so its deletion and another run cannot interleave."""
    box = await _lock_box(session, owner, identifier)
    if box.deleting:
        raise BoxieError(404, "box not found")
    if await _in_use(session, identifier):
        raise BoxieError(409, "box is in use by another run")
    box.last_used_at = cast(datetime, await session.scalar(select(func.clock_timestamp())))
    return box


async def _reserved_bytes(session: AsyncSession, owner: Principal) -> tuple[int, int]:
    """Count every box, and every dry run's copy, under the storage lock."""
    await keyed_lock(session, "boxie/box-storage")
    size = col(Box.workspace_bytes)
    boxes, consumer = (
        await session.exec(
            select(
                func.coalesce(func.sum(size), 0),
                func.coalesce(func.sum(size).filter(col(Box.consumer_id) == owner.consumer_id), 0),
            ).where(col(Box.collected_at).is_(None))
        )
    ).one()
    copies = await session.scalar(select(func.sum(col(BoxCopy.workspace_bytes))))
    return int(boxes) + int(copies or 0), int(consumer)


async def free_device(session: AsyncSession) -> int:
    while True:
        device = MIN_DEVICE + secrets.randbelow(MAX_DEVICE - MIN_DEVICE + 1)
        used = select(Box.id).where(Box.device == device).exists()
        copied = select(BoxCopy.sandbox_id).where(BoxCopy.device == device).exists()
        if not await session.scalar(select(or_(used, copied))):
            return device


async def reserve_copy(
    session: AsyncSession, owner: Principal, sandbox_id: UUID, box: Box, policy: BoxPolicy
) -> None:
    total, _ = await _reserved_bytes(session, owner)
    if total + box.workspace_bytes > policy.total_bytes:
        raise BoxieError(507, "box storage capacity reached")
    session.add(
        BoxCopy(
            sandbox_id=sandbox_id,
            workspace_bytes=box.workspace_bytes,
            device=await free_device(session),
        )
    )
    await session.flush()


async def release_box(session: AsyncSession, sandbox_id: UUID) -> None:
    run = await session.get(BoxRun, sandbox_id)
    if run is not None:
        await session.delete(run)
        await session.exec(
            update(Box).where(col(Box.id) == run.box_id).values(last_used_at=func.clock_timestamp())
        )


class PostgresBoxes:
    """Consumer operations. The supervisor deletes the files of a box marked here."""

    def __init__(self, sessions: SessionFactory, policy: BoxPolicy | None = None) -> None:
        self.sessions, self.policy = sessions, policy or BoxPolicy()

    async def create(
        self, owner: Principal, key: str, workspace_bytes: int | None
    ) -> tuple[BoxView, bool]:
        async with consumer_session(self.sessions) as session:
            _ = await session.connection(execution_options={"isolation_level": "READ COMMITTED"})
            await keyed_lock(session, json.dumps(["box", owner.consumer_id, key]))
            old = await session.scalar(
                select(Box).where(Box.consumer_id == owner.consumer_id, Box.idempotency_key == key)
            )
            if old is not None:
                if workspace_bytes not in (None, old.workspace_bytes):
                    raise BoxieError(409, "idempotency key reused for different request")
                if old.deleting:
                    raise BoxieError(410, "box was deleted")
                run = await session.scalar(select(BoxRun.sandbox_id).where(BoxRun.box_id == old.id))
                return _view(old, run), False
            size = workspace_bytes or self.policy.default_bytes
            if size > self.policy.maximum_bytes:
                raise BoxieError(422, "box workspace exceeds the largest allowed size")
            total, consumer = await _reserved_bytes(session, owner)
            if (
                total + size > self.policy.total_bytes
                or consumer + size > self.policy.consumer_bytes
            ):
                raise BoxieError(507, "box storage capacity reached")
            box = Box(
                id=uuid4(),
                consumer_id=owner.consumer_id,
                idempotency_key=key,
                workspace_bytes=size,
                device=await free_device(session),
            )
            session.add(box)
            await session.flush()
            await session.refresh(box)
            return _view(box, None), True

    async def owned(self, owner: Principal) -> list[BoxView]:
        async with consumer_session(self.sessions) as session:
            rows = await session.exec(
                select(Box, BoxRun.sandbox_id)
                .outerjoin(BoxRun, col(BoxRun.box_id) == col(Box.id))
                .where(Box.consumer_id == owner.consumer_id, col(Box.deleting).is_(False))
                .order_by(col(Box.created_at), col(Box.id))
            )
            return [_view(box, run) for box, run in rows]

    async def get(self, owner: Principal, identifier: UUID) -> BoxView:
        async with consumer_session(self.sessions) as session:
            box = await session.get(Box, identifier)
            if box is None or box.consumer_id != owner.consumer_id or box.deleting:
                raise BoxieError(404, "box not found")
            run = await session.scalar(select(BoxRun.sandbox_id).where(BoxRun.box_id == box.id))
            return _view(box, run)

    async def delete(self, owner: Principal, identifier: UUID) -> None:
        async with consumer_session(self.sessions) as session:
            box = await _lock_box(session, owner, identifier)
            if await _in_use(session, identifier):
                raise BoxieError(409, "box is in use by a run")
            box.deleting = True


class BoxRecords:
    """What the supervisor needs to provide, expire and delete workspaces."""

    def __init__(self, sessions: SessionFactory) -> None:
        self.sessions = sessions

    async def reserved(
        self, owner: Principal, sandbox_id: UUID, box_id: UUID
    ) -> tuple[Box, BoxCopy | None]:
        async with self.sessions() as session:
            box = await session.scalar(
                select(Box)
                .join(BoxRun, col(BoxRun.box_id) == col(Box.id))
                .where(
                    BoxRun.sandbox_id == sandbox_id,
                    Box.id == box_id,
                    Box.consumer_id == owner.consumer_id,
                )
            )
            if box is None:
                raise BoxieError(409, "box is not reserved for this run")
            return box, await session.get(BoxCopy, sandbox_id)

    async def unused_copies(self) -> list[BoxCopy]:
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(BoxCopy).where(
                        ~select(BoxRun).where(BoxRun.sandbox_id == BoxCopy.sandbox_id).exists()
                    )
                )
            )

    async def discarded(self, sandbox_id: UUID) -> None:
        async with self.sessions.begin() as session:
            await session.exec(delete(BoxCopy).where(col(BoxCopy.sandbox_id) == sandbox_id))

    async def initialized(self, box_id: UUID) -> None:
        async with self.sessions.begin() as session:
            await session.exec(update(Box).where(col(Box.id) == box_id).values(initialized=True))

    async def expire(self, idle: timedelta) -> None:
        async with self.sessions.begin() as session:
            await session.exec(
                update(Box)
                .where(
                    col(Box.deleting).is_(False),
                    col(Box.last_used_at) < func.clock_timestamp() - idle,
                    ~select(BoxRun).where(BoxRun.box_id == Box.id).exists(),
                )
                .values(deleting=True)
            )

    async def idle_devices(self) -> list[int]:
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(Box.device).where(
                        col(Box.initialized).is_(True),
                        col(Box.deleting).is_(False),
                        ~select(BoxRun).where(BoxRun.box_id == Box.id).exists(),
                    )
                )
            )

    async def deleting(self, limit: int = 100) -> list[Box]:
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(Box)
                    .where(
                        col(Box.deleting).is_(True),
                        col(Box.collected_at).is_(None),
                        ~select(BoxRun).where(BoxRun.box_id == Box.id).exists(),
                    )
                    .order_by(col(Box.created_at))
                    .limit(limit)
                )
            )

    async def collected(self, box_id: UUID) -> None:
        async with self.sessions.begin() as session:
            await session.exec(
                update(Box).where(col(Box.id) == box_id).values(collected_at=func.clock_timestamp())
            )

    async def purge(self, retention: timedelta) -> None:
        async with self.sessions.begin() as session:
            await session.exec(
                delete(Box).where(
                    col(Box.collected_at) < func.clock_timestamp() - retention,
                    # The backup process still has to remove the copies of this box.
                    col(Box.backed_up_at).is_(None),
                )
            )
