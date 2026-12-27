"""The privileged service entry point; only this process receives a Docker socket."""

from __future__ import annotations

import argparse
import asyncio
import logging
import signal
import time
from collections.abc import AsyncIterator, Callable
from contextlib import AbstractAsyncContextManager, asynccontextmanager, nullcontext
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import TYPE_CHECKING

from boxie.bootstrap.config import SupervisorConfig, read_credential
from boxie.bootstrap.dependencies import database_for
from boxie.persistence.postgres_artifacts import PostgresArtifactStore

if TYPE_CHECKING:
    from fastapi import FastAPI

    from boxie.observability.metrics import Metrics
    from boxie.sandbox.execution.supervisor import Supervisor


def create_supervisor_app(
    supervisor: Supervisor,
    artifacts: PostgresArtifactStore,
    *,
    credential: bytes,
    workers: Callable[[], AbstractAsyncContextManager[None]] | None = None,
    dispatch_ready: Callable[[], bool] | None = None,
    request_completed: Callable[[str, str, str, float], None] | None = None,
) -> FastAPI:
    """Compose process services; the HTTP adapter receives only its required ports."""

    from sqlmodel import select

    from boxie.sandbox.transport.server import create_supervisor_app as create_transport_app

    async def readiness() -> dict[str, bool]:
        try:
            async with asyncio.timeout(5):
                docker_ready = await supervisor.docker.ready()
                async with artifacts.sessions() as session:
                    await session.exec(select(1))
                sql_ready = True
        except Exception:
            docker_ready = sql_ready = False
        return {
            "docker": docker_ready,
            "postgres": sql_ready,
            "execution": supervisor.execution_ready,
            **({"dispatch": dispatch_ready()} if dispatch_ready is not None else {}),
        }

    @asynccontextmanager
    async def lifespan(_app: FastAPI) -> AsyncIterator[None]:
        await supervisor.start()
        try:
            async with workers() if workers is not None else nullcontext():
                yield
        finally:
            await supervisor.close()

    return create_transport_app(
        supervisor,
        artifacts,
        credential=credential,
        readiness=readiness,
        lifespan=lifespan,
        request_completed=request_completed,
    )


def _main(metrics: Metrics, config_path: Path) -> None:
    import uvicorn

    from boxie.bootstrap.workers import create_dispatcher, dispatching
    from boxie.observability.origins import build_origin_lookup
    from boxie.observability.process import (
        background,
        supervisor_cache,
        supervisor_dependencies,
    )
    from boxie.observability.telemetry.logging import install_asyncio_handler, log_dispatcher
    from boxie.persistence.boxes import BoxRecords
    from boxie.persistence.database import database
    from boxie.persistence.jobs import JobReceipts
    from boxie.persistence.notifications import command_notifications
    from boxie.persistence.postgres import PostgresLifecycle
    from boxie.persistence.start_guard import PostgresStartGuard
    from boxie.sandbox.docker import DockerBackend
    from boxie.sandbox.execution.boxes import BoxWorkspaces
    from boxie.sandbox.execution.job import JobRunner
    from boxie.sandbox.execution.ownership import acquire_owner_lock
    from boxie.sandbox.execution.supervisor import Supervisor

    config = SupervisorConfig.from_file(config_path)

    if config.postgres_dsn_file is None:
        raise ValueError("supervisor requires a PostgreSQL credential file")
    if config.container_runtime != "runsc":
        logging.getLogger("boxie.bootstrap.supervisor").warning(
            "sandboxes run without gVisor isolation; use this only for local development"
        )
    dsn_file = config.postgres_dsn_file
    dsn = read_credential(dsn_file, allow_spaces=True).decode()

    async def run() -> None:
        install_asyncio_handler(log_dispatcher())
        with acquire_owner_lock(config.data_dir):
            await run_owned()

    async def run_owned() -> None:
        async with (
            database_for(dsn_file) as sessions,
            database(
                dsn,
                pool_size=1,
                max_overflow=0,
                pool_timeout=0.1,
            ) as telemetry_sessions,
        ):
            artifacts = PostgresArtifactStore(
                sessions, config.data_dir / "artifacts", quota=config.artifact_quota
            )
            await artifacts.prepare()
            docker = DockerBackend(config.docker_timeout)
            boxes = BoxWorkspaces(
                BoxRecords(sessions),
                docker,
                config.data_dir / "boxes",
                config.identity,
                timedelta(days=config.box_idle_days),
            )
            supervisor = Supervisor(
                config,
                docker,
                artifacts.path,
                PostgresStartGuard(sessions),
                lambda: datetime.now(UTC),
                time.monotonic,
                jobs=JobRunner(docker, JobReceipts(sessions)),
                boxes=boxes,
                diagnostics=metrics.transition,
            )

            async def local_ready() -> bool:
                return supervisor.execution_ready

            repository = PostgresLifecycle(
                sessions,
                supervisor,
                config.identity,
                local_ready,
                diagnostics=metrics.transition,
                capacity=config.capacity,
            )
            dispatcher = create_dispatcher(
                repository,
                supervisor,
                listen=lambda: command_notifications(dsn),
                origin=build_origin_lookup(telemetry_sessions),
            )
            credential = read_credential(config.credential_file)
            app = create_supervisor_app(
                supervisor,
                artifacts,
                credential=credential,
                request_completed=metrics.http_completed,
                workers=lambda: dispatching(dispatcher, artifacts, boxes),
                dispatch_ready=lambda: dispatcher.ready,
            )

            def reload_profiles() -> None:
                try:
                    supervisor.profiles.reload()
                except Exception:
                    logging.getLogger("boxie.bootstrap.supervisor").error(
                        "profile reload rejected; retaining approved profiles"
                    )

            loop = asyncio.get_running_loop()
            loop.add_signal_handler(signal.SIGHUP, reload_profiles)
            try:
                server = uvicorn.Server(
                    uvicorn.Config(
                        app,
                        host=config.bind_host,
                        port=config.bind_port,
                        ws="websockets-sansio",
                        ws_max_size=65536,
                        ws_max_queue=4,
                        ws_per_message_deflate=False,
                        access_log=False,
                        log_config=None,
                    )
                )
                async with background(
                    supervisor_cache(metrics, supervisor, dispatcher),
                    supervisor_dependencies(metrics, supervisor, sessions),
                ):
                    await server.serve()
            finally:
                loop.remove_signal_handler(signal.SIGHUP)

    asyncio.run(run())


def main() -> None:
    parser = argparse.ArgumentParser(description="Boxie private sandbox supervisor")
    parser.add_argument("--config", type=Path, required=True)
    args = parser.parse_args()
    from boxie.observability.logging import process_logging

    logs = process_logging("supervisor")
    from boxie.observability.process import run_metrics_process

    run_metrics_process(logs, "supervisor", lambda metrics: _main(metrics, args.config))


if __name__ == "__main__":
    main()
