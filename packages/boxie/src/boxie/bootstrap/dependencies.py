"""Shared construction of SQL access and identity from operator files."""

from contextlib import AbstractAsyncContextManager
from pathlib import Path
from uuid import UUID

from boxie.bootstrap.config import read_credential
from boxie.domain.models import SupervisorIdentity
from boxie.persistence.database import SessionFactory, database


def supervisor_identity(data: dict[str, str]) -> SupervisorIdentity:
    return SupervisorIdentity(UUID(data["installation_id"]), data["host_id"])


def database_for(path: Path) -> AbstractAsyncContextManager[SessionFactory]:
    return database(read_credential(path, allow_spaces=True).decode())
