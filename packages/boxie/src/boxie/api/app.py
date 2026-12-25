"""Construct an unprivileged private API from injected application ports."""

import hashlib
from collections.abc import Awaitable, Callable, Mapping
from pathlib import Path
from types import MappingProxyType
from typing import Self
from uuid import UUID

from fastapi import FastAPI, Request, Response
from fastapi.responses import JSONResponse
from pydantic import BaseModel, ConfigDict, Field, field_validator, model_validator
from starlette.datastructures import Headers
from starlette.middleware.base import RequestResponseEndpoint

from boxie.api.auth import ConsumerAuth
from boxie.api.downloads import JobDownloads
from boxie.api.routes import box_routes, job_routes, routes
from boxie.api.terminal import terminal_routes
from boxie.application.admission import BoxPolicy, JobPolicy
from boxie.application.ports import (
    ArtifactAccess,
    BoxAccess,
    JobAccess,
    ReadyLifecycle,
    TerminalAccess,
)
from boxie.domain.errors import BoxieError
from boxie.http import boxie_error_response, buffer_post_body, create_private_app
from boxie.observability.logging import RequestLogging


class ApiConfig(BaseModel):
    model_config = ConfigDict(frozen=True, extra="forbid", hide_input_in_errors=True)

    release: str = Field(min_length=1)
    consumers: Mapping[str, bytes] = Field(repr=False)
    consumer_key_directory: Path | None = None
    job_policy: JobPolicy = Field(default_factory=JobPolicy)
    box_policy: BoxPolicy = Field(default_factory=BoxPolicy)

    @field_validator("consumers")
    @classmethod
    def copy_credentials(cls, value: Mapping[str, bytes]) -> Mapping[str, bytes]:
        return MappingProxyType(dict(value))

    @model_validator(mode="after")
    def validate_grants(self) -> Self:
        if not self.consumers and self.consumer_key_directory is None:
            raise ValueError("at least one credential source is required")
        if self.job_policy.profile_grants.keys() - self.consumers.keys():
            raise ValueError("job profile grants require a configured consumer")
        return self


def create_app(
    config: ApiConfig,
    lifecycle: ReadyLifecycle,
    artifacts: ArtifactAccess,
    terminal: TerminalAccess,
    *,
    installation_id: UUID | None = None,
    jobs: JobAccess | None = None,
    boxes: BoxAccess | None = None,
    deliver: Callable[[UUID], Awaitable[None]] | None = None,
    request_completed: Callable[[str, str, str, float], None] | None = None,
) -> FastAPI:
    app = create_private_app()
    auth = ConsumerAuth(config.consumers, config.consumer_key_directory)

    @app.middleware("http")
    async def authenticate_and_bound(
        request: Request, call_next: RequestResponseEndpoint
    ) -> Response:
        try:
            if request.url.path != "/healthz":
                request.state.principal = auth.resolve(request.headers.get("Authorization", ""))
            rejection = await buffer_post_body(request)
        except BoxieError as error:
            return boxie_error_response(error)
        if rejection is not None:
            return rejection
        response = await call_next(request)
        if installation_id is not None and (
            (request.method == "POST" and request.url.path == "/v1/sandboxes")
            or (request.method == "DELETE" and request.url.path.startswith("/v1/sandboxes/"))
        ):
            owner = request.state.principal.consumer_id
            response.headers["X-Boxie-Sandbox-Owner"] = hashlib.sha256(
                f"{installation_id}\0{owner}".encode()
            ).hexdigest()
        return response

    @app.get("/healthz")
    async def health() -> dict[str, bool]:
        return {"alive": True}

    @app.get("/readyz")
    async def readiness() -> JSONResponse:
        ready = await lifecycle.ready()
        return JSONResponse(
            {
                "release": config.release,
                "dependencies": {"orchestration": ready},
            },
            status_code=200 if ready else 503,
        )

    app.include_router(routes(lifecycle, artifacts, deliver))
    if jobs is not None:
        downloads = JobDownloads(config.job_policy)
        app.include_router(job_routes(jobs, deliver, downloads))
        app.add_middleware(downloads.middleware)
    if boxes is not None:
        app.include_router(box_routes(boxes))
    app.include_router(terminal_routes(lifecycle, terminal, auth))
    app.add_middleware(
        RequestLogging,
        completed=request_completed,
        accept_incoming=lambda scope: (
            scope.get("path") != "/healthz"
            and auth.accepts(Headers(scope=scope).get("authorization", ""))
        ),
    )
    return app
