"""PostgreSQL notifications that a command was committed. They only save time."""

from collections.abc import AsyncIterator

import psycopg
from psycopg import sql
from psycopg.conninfo import make_conninfo

from boxie.persistence.database import LIVENESS

COMMANDS_CHANNEL = "boxie_commands"
PROBE_SECONDS = 30


async def command_notifications(dsn: str) -> AsyncIterator[None]:
    async with await psycopg.AsyncConnection.connect(
        make_conninfo(dsn, **LIVENESS), autocommit=True
    ) as connection:
        await connection.execute(
            sql.SQL("LISTEN {}").format(sql.Identifier(COMMANDS_CHANNEL)), prepare=False
        )
        yield  # Commands committed before this connection listened need a scan.
        while True:
            async for _ in connection.notifies(timeout=PROBE_SECONDS, stop_after=1):
                yield
            # An idle connection can be dead without an error, so ask the server.
            await connection.execute("SELECT 1")
