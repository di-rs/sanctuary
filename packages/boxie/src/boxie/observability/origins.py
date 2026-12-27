"""Best-effort lookup of the request that caused a lifecycle step."""

from collections.abc import Awaitable, Callable
from uuid import UUID, uuid5

from sqlmodel import select

from boxie.observability.telemetry.context import request_context
from boxie.persistence.database import SessionFactory
from boxie.persistence.models import Sandbox


def build_origin_lookup(sessions: SessionFactory) -> Callable[[UUID, str], Awaitable[str | None]]:
    async def lookup(sandbox_id: UUID, step: str) -> str | None:
        with request_context(None):
            async with sessions() as session:
                origins = (
                    await session.exec(
                        select(Sandbox.creation_request_id, Sandbox.stop_request_id).where(
                            Sandbox.id == sandbox_id
                        )
                    )
                ).one_or_none()
        if origins is None:
            return None
        creation, stop = origins
        if step == "ensure":
            return str(creation) if creation else None
        if step == "provisioning_failed" and stop is None:
            return str(creation) if creation else None
        if step == "stop" and stop is None:
            return str(uuid5(sandbox_id, step))
        return str(stop) if stop else None

    return lookup
