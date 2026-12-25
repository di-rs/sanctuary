"""Consumer-facing transactions and the advisory locks they share."""

import hashlib
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager

import psycopg
from sqlalchemy import func
from sqlalchemy.exc import DBAPIError
from sqlalchemy.exc import TimeoutError as PoolTimeout
from sqlmodel import select
from sqlmodel.ext.asyncio.session import AsyncSession

from boxie.domain.errors import BoxieError
from boxie.persistence.database import SessionFactory


@asynccontextmanager
async def consumer_session(sessions: SessionFactory) -> AsyncIterator[AsyncSession]:
    """Translate availability failures through commit acknowledgement; never retry."""
    try:
        async with sessions() as session, session.begin():
            yield session
    except PoolTimeout:
        raise BoxieError(503, "persistence unavailable") from None
    except DBAPIError as error:
        original = error.orig
        if isinstance(original, psycopg.OperationalError):
            state = original.sqlstate
            if (
                (type(original) is psycopg.OperationalError and state is None)
                or (state is not None and state.startswith(("08", "53")))
                or state in {"40001", "40P01", "55P03", "57014", "57P01", "57P02", "57P03"}
            ):
                raise BoxieError(503, "persistence unavailable") from None
        raise


async def keyed_lock(session: AsyncSession, key: str) -> None:
    # Collisions only serialize unrelated keys; unique constraints remain authoritative.
    number = int.from_bytes(hashlib.sha256(key.encode()).digest()[:8], signed=True)
    await session.exec(select(func.pg_advisory_xact_lock(number)))
