"""Consumer schemas exclude all supervisor ownership and privileged configuration."""

import hashlib
from collections.abc import Awaitable, Callable
from dataclasses import asdict
from typing import Annotated, cast
from uuid import UUID

from fastapi import APIRouter, Header, Request, Response
from fastapi.encoders import jsonable_encoder
from fastapi.responses import JSONResponse

from boxie.api.downloads import JobDownloads
from boxie.application.ports import ArtifactAccess, BoxAccess, JobAccess, Lifecycle
from boxie.contracts.boxes import BoxList, BoxView, CreateBox
from boxie.contracts.consumer import ConsumerView, CreateSandboxWire, ViewWire
from boxie.contracts.jobs import CreateJob, JobCancellationView, JobResultView, JobState, JobView
from boxie.domain.models import Principal, TerminationReason


def principal(request: Request) -> Principal:
    return cast(Principal, request.state.principal)


def routes(
    lifecycle: Lifecycle,
    artifacts: ArtifactAccess,
    deliver: Callable[[UUID], Awaitable[None]] | None = None,
) -> APIRouter:
    router = APIRouter()

    @router.get("/v1/consumer")
    async def consumer(request: Request) -> ConsumerView:
        return ConsumerView(id=principal(request).consumer_id)

    @router.put("/v1/artifacts/{artifact_id}")
    async def put(
        artifact_id: UUID,
        request: Request,
        x_content_sha256: Annotated[str, Header(pattern=r"^[a-f0-9]{64}$")],
    ) -> JSONResponse:
        result = await artifacts.put(
            principal(request), artifact_id, x_content_sha256, request.stream()
        )
        return JSONResponse(
            jsonable_encoder(asdict(result.artifact)), status_code=201 if result.created else 200
        )

    @router.delete("/v1/artifacts/{artifact_id}", status_code=204)
    async def retire(artifact_id: UUID, request: Request) -> Response:
        await artifacts.retire(principal(request), artifact_id)
        return Response(status_code=204)

    @router.post("/v1/sandboxes", status_code=202)
    async def submit(
        body: CreateSandboxWire,
        request: Request,
        idempotency_key: Annotated[str, Header(min_length=1, max_length=200)],
    ) -> ViewWire:
        view = await lifecycle.submit(principal(request), idempotency_key, body.domain())
        if deliver is not None:
            await deliver(view.id)
        return ViewWire.from_domain(view)

    @router.get("/v1/sandboxes/{sandbox_id}")
    async def get(sandbox_id: UUID, request: Request) -> ViewWire:
        return ViewWire.from_domain(await lifecycle.get(principal(request), sandbox_id))

    @router.delete("/v1/sandboxes/{sandbox_id}")
    async def terminate(sandbox_id: UUID, request: Request) -> ViewWire:
        view = await lifecycle.terminate(
            principal(request), sandbox_id, TerminationReason.REQUESTED
        )
        if deliver is not None:
            await deliver(view.id)
        return ViewWire.from_domain(view)

    return router


def job_routes(
    jobs: JobAccess, deliver: Callable[[UUID], Awaitable[None]] | None, downloads: JobDownloads
) -> APIRouter:
    router = APIRouter(prefix="/v1/jobs")

    @router.post("", status_code=202)
    async def submit_job(
        body: CreateJob,
        request: Request,
        idempotency_key: Annotated[str, Header(min_length=1, max_length=200)],
    ) -> JobView:
        job = await jobs.submit_job(principal(request), idempotency_key, body.domain())
        if deliver is not None and job.state == "queued":
            await deliver(job.id)
        return job

    @router.get("/{job_id}")
    async def get_job(job_id: UUID, request: Request) -> JobView:
        return await jobs.get_job(principal(request), job_id)

    @router.delete("/{job_id}")
    async def cancel_job(job_id: UUID, request: Request) -> JobCancellationView:
        job = await jobs.cancel_job(principal(request), job_id)
        if (
            deliver is not None
            and job.cleanup_pending
            and job.state not in (JobState.SUCCEEDED, JobState.FAILED)
        ):
            await deliver(job.id)
        return job

    @router.get("/{job_id}/result")
    async def get_result(job_id: UUID, request: Request, response: Response) -> JobResultView:
        owner = principal(request)
        downloads.acquire(request, owner.consumer_id)
        response.headers["Cache-Control"] = "no-store"
        return await jobs.get_result(owner, job_id)

    @router.get("/{job_id}/files")
    async def get_files(job_id: UUID, request: Request) -> Response:
        owner = principal(request)
        downloads.acquire(request, owner.consumer_id)
        files = await jobs.get_files(owner, job_id)
        return Response(
            files,
            media_type="application/zip",
            headers={
                "Cache-Control": "no-store",
                "X-Content-SHA256": hashlib.sha256(files).hexdigest(),
            },
        )

    return router


def box_routes(boxes: BoxAccess) -> APIRouter:
    router = APIRouter(prefix="/v1/boxes")

    @router.post("", status_code=201)
    async def create_box(
        body: CreateBox,
        request: Request,
        response: Response,
        idempotency_key: Annotated[str, Header(min_length=1, max_length=200)],
    ) -> BoxView:
        box, created = await boxes.create(principal(request), idempotency_key, body.workspace_bytes)
        response.status_code = 201 if created else 200
        return box

    @router.get("")
    async def list_boxes(request: Request) -> BoxList:
        return BoxList(boxes=await boxes.owned(principal(request)))

    @router.get("/{box_id}")
    async def get_box(box_id: UUID, request: Request) -> BoxView:
        return await boxes.get(principal(request), box_id)

    @router.delete("/{box_id}", status_code=204)
    async def delete_box(box_id: UUID, request: Request) -> Response:
        await boxes.delete(principal(request), box_id)
        return Response(status_code=204)

    return router
