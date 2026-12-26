"""Unprivileged API composition root: secrets and supervisor origin are operator-owned."""

from __future__ import annotations

import argparse
import asyncio
import hmac
import json
from pathlib import Path
from typing import TYPE_CHECKING

from pydantic import Field

from boxie.api.app import ApiConfig
from boxie.bootstrap.config import FileOwnedSettings, validate_file_model
from boxie.domain.models import SupervisorIdentity

if TYPE_CHECKING:
    from boxie.observability.metrics import Metrics


class ApiProcessConfig(FileOwnedSettings):
    api: ApiConfig
    supervisor_url: str
    supervisor_credential: bytes = Field(repr=False)
    postgres_dsn_file: Path
    identity: SupervisorIdentity
    bind_host: str = "127.0.0.1"
    bind_port: int = 8090
    request_timeout: float = 20


def load_configuration(path: Path) -> ApiProcessConfig:
    from pydantic import TypeAdapter, ValidationError

    from boxie.bootstrap.config import read_credential
    from boxie.bootstrap.dependencies import supervisor_identity
    from boxie.contracts.common import ConsumerId

    data = json.loads(path.read_text())
    supervisor = read_credential(Path(data.pop("supervisor_credential_file")))
    consumers = {
        consumer: read_credential(Path(secret))
        for consumer, secret in data.pop("consumer_credential_files").items()
    }
    values = list(consumers.values())
    if any(hmac.compare_digest(supervisor, value) for value in values) or len(set(values)) != len(
        values
    ):
        raise ValueError("supervisor and consumer credentials must be distinct")
    # Consumer IDs obey the same wire constraint as the supervisor's trusted identity field.
    for consumer in consumers:
        try:
            TypeAdapter(ConsumerId).validate_python(consumer)
        except ValidationError:
            raise ValueError("invalid consumer ID") from None
    api = validate_file_model(
        ApiConfig,
        {
            "release": data.pop("release"),
            "consumers": consumers,
            "consumer_key_directory": data.pop("consumer_key_directory", None),
            "job_policy": data.pop("job_policy", {}),
            "box_policy": data.pop("box_policy", {}),
        },
    )
    if "identity" not in data:
        raise ValueError("supervisor identity required")
    data["identity"] = supervisor_identity(data.pop("identity"))
    return validate_file_model(
        ApiProcessConfig, {"api": api, "supervisor_credential": supervisor, **data}
    )


def _main(metrics: Metrics, config_path: Path) -> None:
    import uvicorn

    from boxie.api.app import create_app
    from boxie.bootstrap.dependencies import database_for
    from boxie.observability.process import api_dependencies, background
    from boxie.observability.snapshot import refresh_snapshots
    from boxie.observability.telemetry.logging import install_asyncio_handler, log_dispatcher
    from boxie.persistence.boxes import PostgresBoxes
    from boxie.persistence.postgres import PostgresLifecycle
    from boxie.sandbox.transport.client import SupervisorClient

    config = load_configuration(config_path)

    async def run() -> None:
        install_asyncio_handler(log_dispatcher())
        # Status, retries and stops need only PostgreSQL. New admission also needs the supervisor.
        async with (
            database_for(config.postgres_dsn_file) as sessions,
            SupervisorClient(
                config.supervisor_url,
                config.supervisor_credential,
                timeout=config.request_timeout,
            ) as supervisor,
        ):
            lifecycle = PostgresLifecycle(
                sessions,
                supervisor,
                config.identity,
                supervisor.ready,
                diagnostics=metrics.transition,
                job_policy=config.api.job_policy,
                box_policy=config.api.box_policy,
            )
            app = create_app(
                config.api,
                lifecycle,
                supervisor,
                supervisor,
                installation_id=config.identity.installation_id,
                jobs=lifecycle,
                boxes=PostgresBoxes(sessions, config.api.box_policy),
                request_completed=metrics.http_completed,
            )
            server = uvicorn.Server(
                uvicorn.Config(
                    app,
                    host=config.bind_host,
                    port=config.bind_port,
                    ws="websockets-sansio",
                    ws_max_size=16384,
                    ws_max_queue=4,
                    ws_per_message_deflate=False,
                    access_log=False,
                    log_config=None,
                )
            )
            async with background(
                refresh_snapshots(metrics, config.postgres_dsn_file),
                api_dependencies(metrics, supervisor),
            ):
                await server.serve()

    asyncio.run(run())


def main() -> None:
    parser = argparse.ArgumentParser(description="Boxie private sandbox api")
    parser.add_argument("--config", type=Path, required=True)
    args = parser.parse_args()
    from boxie.observability.logging import process_logging

    logs = process_logging("api")
    from boxie.observability.process import run_metrics_process

    run_metrics_process(logs, "api", lambda metrics: _main(metrics, args.config))


if __name__ == "__main__":
    main()
