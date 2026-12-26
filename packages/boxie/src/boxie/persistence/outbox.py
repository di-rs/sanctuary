"""Committed commands waiting for the supervisor; reading one twice is safe."""

from uuid import UUID

from pydantic import BaseModel, ConfigDict
from sqlalchemy import func, update
from sqlmodel import col, select

from boxie.domain.models import SupervisorIdentity
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import CapacitySlot, Outbox, Sandbox


class OutboxEvent(BaseModel):
    model_config = ConfigDict(frozen=True, extra="forbid", hide_input_in_errors=True)

    id: UUID
    sandbox_id: UUID
    request_id: UUID | None = None


class PostgresOutbox:
    def __init__(
        self, sessions: SessionFactory, identity: SupervisorIdentity | None = None
    ) -> None:
        self.sessions, self.identity = sessions, identity

    async def pending(self, sandbox_id: UUID | None = None) -> list[OutboxEvent]:
        async with self.sessions() as session:
            query = select(Outbox).where(col(Outbox.delivered_at).is_(None))
            if self.identity is not None:
                query = query.join(Sandbox, col(Outbox.sandbox_id) == col(Sandbox.id)).where(
                    Sandbox.installation_id == self.identity.installation_id,
                    Sandbox.host_id == self.identity.host_id,
                )
            if sandbox_id is not None:
                query = query.where(Outbox.sandbox_id == sandbox_id)
            rows = (
                await session.exec(query.order_by(col(Outbox.created_at), col(Outbox.id)).limit(32))
            ).all()
            return [
                OutboxEvent(id=row.id, sandbox_id=row.sandbox_id, request_id=row.request_id)
                for row in rows
            ]

    async def acknowledge(self, events: list[OutboxEvent]) -> None:
        async with self.sessions() as session, session.begin():
            await session.exec(
                update(Outbox)
                .where(
                    col(Outbox.id).in_([event.id for event in events]),
                    col(Outbox.delivered_at).is_(None),
                )
                .values(delivered_at=func.clock_timestamp())
            )

    async def unfinished(self) -> list[UUID]:
        """Every sandbox that still holds capacity, whatever happened to its commands."""
        async with self.sessions() as session:
            query = select(Sandbox.id).join(
                CapacitySlot, col(CapacitySlot.sandbox_id) == col(Sandbox.id)
            )
            if self.identity is not None:
                query = query.where(
                    Sandbox.installation_id == self.identity.installation_id,
                    Sandbox.host_id == self.identity.host_id,
                )
            return list((await session.exec(query.order_by(col(Sandbox.accepted_at)))).all())
