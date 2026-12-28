"""SQL facts that decide which boxes to back up, forget or restore."""

from datetime import datetime
from typing import Protocol
from uuid import UUID

from sqlalchemy import func, or_, update
from sqlmodel import col, select

from boxie.domain.errors import BoxieError
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import Box, BoxCopy, BoxRun


class Description(Protocol):
    @property
    def id(self) -> UUID: ...
    @property
    def consumer_id(self) -> str: ...
    @property
    def idempotency_key(self) -> str: ...
    @property
    def workspace_bytes(self) -> int: ...
    @property
    def device(self) -> int: ...
    @property
    def created_at(self) -> datetime: ...
    @property
    def last_used_at(self) -> datetime: ...


_idle = ~select(BoxRun).where(BoxRun.box_id == Box.id).exists()


class BoxBackupRecords:
    def __init__(self, sessions: SessionFactory) -> None:
        self.sessions = sessions

    async def due(self) -> list[Box]:
        """Boxes whose last run ended after their last backup, longest waiting first."""
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(Box)
                    .where(
                        col(Box.initialized).is_(True),
                        col(Box.deleting).is_(False),
                        or_(
                            col(Box.backed_up_at).is_(None),
                            col(Box.backed_up_at) < col(Box.last_used_at),
                        ),
                        _idle,
                    )
                    .order_by(col(Box.last_used_at))
                )
            )

    async def untouched(self, box: Box) -> bool:
        """Admitting a run and ending it both change last_used_at."""
        async with self.sessions() as session:
            return (
                await session.scalar(
                    select(Box.id).where(
                        Box.id == box.id,
                        Box.last_used_at == box.last_used_at,
                        col(Box.deleting).is_(False),
                        _idle,
                    )
                )
            ) is not None

    async def started(self, box: Box) -> None:
        async with self.sessions.begin() as session:
            await session.exec(update(Box).where(col(Box.id) == box.id).values(copied=True))

    async def backed_up(self, box: Box) -> None:
        async with self.sessions.begin() as session:
            await session.exec(
                update(Box).where(col(Box.id) == box.id).values(backed_up_at=box.last_used_at)
            )

    async def forgotten(self) -> list[UUID]:
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(Box.id).where(col(Box.deleting).is_(True), col(Box.copied).is_(True))
                )
            )

    async def dropped(self, box_id: UUID) -> None:
        async with self.sessions.begin() as session:
            await session.exec(update(Box).where(col(Box.id) == box_id).values(copied=False))

    async def deleted(self, candidates: list[UUID]) -> list[UUID]:
        """Only a recorded deletion counts: an empty database must not erase every copy."""
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(Box.id).where(col(Box.id).in_(candidates), col(Box.deleting).is_(True))
                )
            )

    async def saved(self) -> list[Box]:
        """Boxes that must have files on this host."""
        async with self.sessions() as session:
            return list(
                await session.exec(
                    select(Box).where(col(Box.initialized).is_(True), col(Box.deleting).is_(False))
                )
            )

    async def collecting(self) -> set[UUID]:
        async with self.sessions() as session:
            return set(await session.exec(select(Box.id).where(col(Box.deleting).is_(True))))

    async def kept(self, box_id: UUID) -> bool:
        """Files still on this host can be newer than their record, so they are copied again."""
        async with self.sessions.begin() as session:
            known = await session.exec(
                update(Box)
                .where(col(Box.id) == box_id, col(Box.deleting).is_(False))
                .values(initialized=True, backed_up_at=None, last_used_at=func.clock_timestamp())
                .returning(col(Box.id))
            )
            return known.first() is not None

    async def refusal(self, description: Description) -> str | None:
        async with self.sessions() as session:
            box = await session.get(Box, description.id)
            if box is None:
                taken = await session.scalar(
                    select(Box.id).where(
                        Box.consumer_id == description.consumer_id,
                        Box.idempotency_key == description.idempotency_key,
                    )
                )
                if taken is not None:
                    raise BoxieError(409, f"box {taken} already has its key")
                if await session.scalar(
                    select(
                        or_(
                            select(Box.id).where(Box.device == description.device).exists(),
                            select(BoxCopy.sandbox_id)
                            .where(BoxCopy.device == description.device)
                            .exists(),
                        )
                    )
                ):
                    raise BoxieError(409, "another box already has its loop device")
                return None
            if box.deleting:
                return "skipped, it was deleted"
            if (
                box.consumer_id != description.consumer_id
                or box.workspace_bytes != description.workspace_bytes
            ):
                raise BoxieError(409, "the database describes a different box")
            return None

    async def restored(self, description: Description, *, from_copy: bool = True) -> None:
        """Give the box its record back, for files from a copy or files still on this host."""
        async with self.sessions.begin() as session:
            now = await session.scalar(select(func.clock_timestamp()))
            assert now is not None
            box = await session.scalar(
                select(Box).where(Box.id == description.id).with_for_update()
            )
            if box is None:
                box = Box(
                    id=description.id,
                    consumer_id=description.consumer_id,
                    idempotency_key=description.idempotency_key,
                    workspace_bytes=description.workspace_bytes,
                    # Docker can still hold a volume of this box that names its device.
                    device=description.device,
                    created_at=description.created_at,
                )
                session.add(box)
            if box.deleting:
                raise BoxieError(409, "it was deleted meanwhile")
            box.initialized = box.copied = True
            # Unused time starts again.
            box.last_used_at = now
            # Files still on this host can be newer than their copy, so they are copied again.
            box.backed_up_at = now if from_copy else None
            if from_copy:
                box.restored_from = description.last_used_at
