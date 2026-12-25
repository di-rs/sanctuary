"""Submit a script as a job, then rejoin it by ID until Boxie records an outcome."""

import hashlib
import io
import json
import time
import zipfile
from base64 import b64decode
from collections.abc import Callable
from contextlib import suppress
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from uuid import NAMESPACE_URL, UUID, uuid5

import httpx

SCRIPT_NAME = "run.sh"
PROFILE = "shell"
COMMAND = ("/usr/local/bin/shish", "--bash", "--system-utilities", f"/opt/artifact/{SCRIPT_NAME}")
FINISHED = {"succeeded", "failed"}
UNFINISHED = {"queued", "starting", "running"}
POLL_SECONDS = 0.5
OUTAGE_SECONDS = 300
RELEASE_SECONDS = 5


class JobError(Exception):
    """A request or job failure the person running the command can act on."""

    def __init__(self, message: str, status: int | None = None) -> None:
        super().__init__(message)
        self.status = status

    @property
    def refused(self) -> bool:
        """Whether Boxie answered that it did not accept the request."""
        return self.status is not None and self.status < 500


@dataclass(frozen=True)
class JobOutcome:
    exit_code: int
    stdout: bytes
    stderr: bytes
    truncated: bool
    files: bytes | None
    files_omitted: bool
    changes: list[dict[str, str]] | None = None
    changes_omitted: bool = False


def read_tree(directory: Path) -> dict[str, bytes]:
    """Read regular files by relative name. Boxie refuses links, so name the first one here."""
    if not directory.is_dir():
        raise JobError(f"{directory} is not a directory")
    files = {}
    for path in sorted(directory.rglob("*")):
        name = path.relative_to(directory).as_posix()
        if path.is_symlink():
            raise JobError(f"{name} is a link; Boxie accepts only regular files")
        if path.is_file():
            files[name] = path.read_bytes()
    return files


def detail(response: httpx.Response) -> str:
    try:
        return f"HTTP {response.status_code}: {response.json()['detail']}"
    except ValueError, KeyError, TypeError:
        return f"HTTP {response.status_code}"


def pack(script: bytes, inputs: dict[str, bytes]) -> bytes:
    """Build the same ZIP for the same content, so a retry is an exact retry."""
    if SCRIPT_NAME in inputs:
        raise JobError(f"an input cannot be named {SCRIPT_NAME}; Boxie stores the script there")
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        for name, content in sorted({SCRIPT_NAME: script, **inputs}.items()):
            archive.writestr(zipfile.ZipInfo(name), content)
    return buffer.getvalue()


def prepare_directory(directory: Path) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    if any(directory.iterdir()):
        raise JobError(f"{directory} is not empty")


def save_files(archive: bytes, directory: Path) -> list[str]:
    """Extract into a new or empty directory. The names came from the job."""
    prepare_directory(directory)
    with zipfile.ZipFile(io.BytesIO(archive)) as bundle:
        entries = bundle.infolist()
        for entry in entries:
            target = directory / entry.filename
            if not target.resolve().is_relative_to(directory.resolve()):
                raise JobError("a saved file points outside the output directory")
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(bundle.read(entry))
            if entry.external_attr >> 16 & 0o100:
                target.chmod(target.stat().st_mode | 0o111)
        return [entry.filename for entry in entries]


class JobClient:
    def __init__(
        self,
        http: httpx.Client,
        *,
        sleep: Callable[[float], None] = time.sleep,
        monotonic: Callable[[], float] = time.monotonic,
    ) -> None:
        self.http, self.sleep, self.monotonic = http, sleep, monotonic

    def _send(self, request: Callable[[], httpx.Response]) -> httpx.Response:
        """Every request here is safe to repeat, so wait out a restart or a full queue."""
        deadline = self.monotonic() + OUTAGE_SECONDS
        delay = POLL_SECONDS
        response = None
        while response is None:
            try:
                attempt = request()
                if attempt.status_code not in (429, 500, 502, 503, 504):
                    response = attempt
                    continue
                problem = detail(attempt)
            except httpx.TransportError as error:
                problem = type(error).__name__
            if self.monotonic() + delay > deadline:
                raise JobError(f"Boxie stayed unavailable ({problem})")
            self.sleep(delay)
            delay = min(10, delay * 2)
        if response.is_error:
            raise JobError(detail(response), response.status_code)
        return response

    def _send_when_released(self, request: Callable[[], httpx.Response]) -> httpx.Response:
        """A finished job holds its box until Boxie has confirmed that its container is gone."""
        deadline = self.monotonic() + RELEASE_SECONDS
        while True:
            try:
                return self._send(request)
            except JobError as error:
                if "box is in use" not in str(error) or self.monotonic() >= deadline:
                    raise
            self.sleep(POLL_SECONDS)

    def create_box(self, workspace_bytes: int | None, key: str) -> UUID:
        body = {} if workspace_bytes is None else {"workspace_bytes": workspace_bytes}
        response = self._send(
            lambda: self.http.post("/v1/boxes", json=body, headers={"Idempotency-Key": key})
        )
        return UUID(response.json()["id"])

    def boxes(self) -> list[dict[str, Any]]:
        return list(self._send(lambda: self.http.get("/v1/boxes")).json()["boxes"])

    def delete_box(self, box: UUID) -> None:
        self._send_when_released(lambda: self.http.delete(f"/v1/boxes/{box}"))

    def submit(
        self, archive: bytes, key: str, box: UUID | None = None, *, dry_run: bool = False
    ) -> UUID:
        """Submit once per key. Repeating a key returns the job it already created."""
        digest = hashlib.sha256(archive).hexdigest()
        consumer = self._send(lambda: self.http.get("/v1/consumer")).json()["id"]
        # Artifact IDs are global but keys belong to a consumer. Different content under a used
        # key must be a different request, which Boxie refuses.
        artifact = uuid5(NAMESPACE_URL, json.dumps(["boxie-job", consumer, key, digest]))
        body: dict[str, Any] = {
            "artifact_id": str(artifact),
            "profile_id": PROFILE,
            "command": COMMAND,
        }
        if box is not None:
            body["box_id"] = str(box)
        if dry_run:
            body["dry_run"] = True

        def create() -> httpx.Response:
            return self._send_when_released(
                lambda: self.http.post("/v1/jobs", json=body, headers={"Idempotency-Key": key})
            )

        try:
            response = create()
        except JobError as error:
            if error.status != 404:
                raise
            try:
                self._send(
                    lambda: self.http.put(
                        f"/v1/artifacts/{artifact}",
                        content=archive,
                        headers={"X-Content-SHA256": digest},
                    )
                )
            except JobError as conflict:
                # Another run of this same submission got here first. Its job answers the key.
                if conflict.status != 409:
                    raise
            try:
                response = create()
            except JobError as error:
                if error.refused:
                    self._discard(artifact)
                raise
        # An admitted job holds its own reference, so Boxie can delete the input after it.
        self._discard(artifact)
        return UUID(response.json()["id"])

    def _discard(self, artifact: UUID) -> None:
        """Try once: a failed clean-up must not hide or delay the answer to a submission."""
        with suppress(httpx.TransportError):
            self.http.delete(f"/v1/artifacts/{artifact}")

    def wait(self, job: UUID) -> JobOutcome:
        delay = POLL_SECONDS
        while (state := self._send(lambda: self.http.get(f"/v1/jobs/{job}")).json()["state"]) in (
            UNFINISHED
        ):
            self.sleep(delay)
            delay = min(5, delay * 1.5)
        if state == "outcome_unknown":
            raise JobError(
                "Boxie cannot tell how the job ended. It may have run in full, in part or not at "
                "all. Check its effects before running it again."
            )
        if state not in FINISHED:
            raise JobError("the job was stopped before it started")
        result = self._send(lambda: self.http.get(f"/v1/jobs/{job}/result")).json()
        files = None
        if result.get("files_bytes"):
            response = self._send(lambda: self.http.get(f"/v1/jobs/{job}/files"))
            files = response.content
            if hashlib.sha256(files).hexdigest() != response.headers.get("X-Content-SHA256"):
                raise JobError("the saved files arrived damaged")
        return JobOutcome(
            result["exit_code"],
            b64decode(result["stdout_base64"]),
            b64decode(result["stderr_base64"]),
            result["truncated"],
            files,
            result.get("files_omitted", False),
            result.get("changes"),
            result.get("changes_omitted", False),
        )
