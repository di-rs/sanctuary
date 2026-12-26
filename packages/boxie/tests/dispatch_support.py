"""Real SQL and HTTP around a supervisor that dispatches its own work."""

import json
import time
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from datetime import UTC, datetime
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import httpx
from boxie.api.app import ApiConfig, create_app
from boxie.bootstrap.supervisor import create_supervisor_app
from boxie.bootstrap.workers import create_dispatcher
from boxie.dispatch.dispatcher import Dispatcher
from boxie.persistence.database import database
from boxie.persistence.migrate import migrate
from boxie.persistence.notifications import command_notifications
from boxie.persistence.outbox import PostgresOutbox
from boxie.persistence.postgres import PostgresLifecycle
from boxie.persistence.postgres_artifacts import PostgresArtifactStore
from boxie.persistence.start_guard import PostgresStartGuard
from boxie.sandbox.execution.supervisor import Supervisor
from boxie.sandbox.transport.client import SupervisorClient
from boxie_test_support.api import CONSUMER_AUTH, serve
from boxie_test_support.execution import Daemon
from boxie_test_support.supervisor import configuration


@asynccontextmanager
async def lifecycle_stack(dsn: str, root: Path) -> AsyncIterator[Any]:
    migrate(dsn)
    config = configuration(root)
    profiles = json.loads(config.profiles_file.read_text())
    profiles["shell"]["commands"].append(["/bin/sh", "-c", "SECRET-COMMAND"])
    profiles["shell"]["env"]["PRIVATE"] = ["SECRET-ENV-SNAPSHOT"]
    config.profiles_file.write_text(json.dumps(profiles))
    daemon = Daemon()
    async with database(dsn) as sessions:
        artifacts = PostgresArtifactStore(sessions, root / "artifacts")
        supervisor = Supervisor(
            config,
            daemon,
            artifacts.path,
            PostgresStartGuard(sessions),
            lambda: datetime.now(UTC),
            time.monotonic,
        )
        app = create_supervisor_app(supervisor, artifacts, credential=b"supervisor-test-secret")
        async with (
            serve(app) as origin,
            SupervisorClient(origin, b"supervisor-test-secret") as control,
        ):
            life = PostgresLifecycle(sessions, control, config.identity, control.ready)
            api = create_app(
                ApiConfig(release="test", consumers={"one": b"consumer-one-secret"}),
                life,
                control,
                control,
            )

            def dispatcher(*, listening: bool = True, **options: Any) -> Dispatcher:
                listen = (lambda: command_notifications(dsn)) if listening else None
                return create_dispatcher(life, supervisor, listen=listen, **options)

            async with (
                serve(api) as url,
                httpx.AsyncClient(base_url=url, headers=CONSUMER_AUTH) as http,
            ):
                yield SimpleNamespace(
                    http=http,
                    life=life,
                    supervisor=supervisor,
                    daemon=daemon,
                    sessions=sessions,
                    artifacts=artifacts,
                    outbox=PostgresOutbox(sessions, config.identity),
                    dispatcher=dispatcher,
                )
