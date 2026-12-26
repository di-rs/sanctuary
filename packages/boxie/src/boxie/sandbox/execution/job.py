"""Run one authorized non-TTY command and publish its bounded result."""

import asyncio
import io
import struct
import zipfile
from base64 import b64decode
from collections.abc import AsyncIterator
from pathlib import PurePosixPath
from typing import TYPE_CHECKING
from uuid import UUID

from aiodocker.exceptions import DockerError
from aiohttp import ClientError
from sqlalchemy.exc import InterfaceError, OperationalError

from boxie.domain.models import TerminationReason
from boxie.persistence.jobs import JobReceipts
from boxie.persistence.models import JobResult
from boxie.sandbox.docker import DockerBackend

if TYPE_CHECKING:
    from boxie.sandbox.execution.sandbox import SandboxExecution

RETRY_SECONDS = 1
MAX_READS_AFTER_EXIT = 3
MAX_FRAME_BYTES = 32768
COMPLETION = struct.Struct(">16sQQQQQIBB")
FILE_HEADER = struct.Struct(">BQ")


class CaptureInterrupted(Exception):
    """The log ended before its completion record."""


class _CaptureReader:
    """Docker may split the base64 text at any character."""

    def __init__(self, log: AsyncIterator[str]) -> None:
        self.log = log
        self.encoded = ""
        self.pending = bytearray()

    async def read(self, size: int) -> bytes:
        while len(self.pending) < size:
            text = await anext(self.log, None)
            if text is None:
                raise CaptureInterrupted
            self.encoded += text.rstrip("\n")
            usable = len(self.encoded) - len(self.encoded) % 4
            self.pending.extend(b64decode(self.encoded[:usable], validate=True))
            self.encoded = self.encoded[usable:]
        data = self.pending[:size]
        del self.pending[:size]
        return bytes(data)


class _SavedFiles:
    """Rebuild the output directory as a ZIP. Its names came from an untrusted job."""

    def __init__(self) -> None:
        self.buffer = io.BytesIO()
        self.archive = zipfile.ZipFile(self.buffer, "w")
        self.count = self.size = self.missing = 0
        self.unsupported_name = False
        self.info = zipfile.ZipInfo()
        self.content = bytearray()

    def begin(self, header: bytes) -> None:
        executable, self.missing = FILE_HEADER.unpack_from(header)
        self.count += 1
        self.size += self.missing
        self.content.clear()
        try:
            name = header[FILE_HEADER.size :].decode()
        except UnicodeDecodeError:
            self.unsupported_name, name = True, "unsupported"
        if PurePosixPath(name).is_absolute() or {"", ".", ".."} & set(name.split("/")):
            raise RuntimeError("invalid job file name")
        self.info = zipfile.ZipInfo(name)
        self.info.external_attr = (0o100755 if executable else 0o100644) << 16
        self._finish()

    def append(self, chunk: bytes) -> None:
        if len(chunk) > self.missing:
            raise RuntimeError("invalid job file frame")
        self.content.extend(chunk)
        self.missing -= len(chunk)
        self._finish()

    def _finish(self) -> None:
        if not self.missing:
            self.archive.writestr(self.info, bytes(self.content))

    def close(self) -> bytes | None:
        self.archive.close()
        return self.buffer.getvalue() if self.count and not self.unsupported_name else None


async def captured_result(log: AsyncIterator[str], job_id: UUID, limit: int) -> JobResult:
    reader = _CaptureReader(log)
    if await reader.read(4) != b"BXJ2":
        raise RuntimeError("job output capture unavailable")
    nonce = await reader.read(16)
    outputs = (bytearray(), bytearray())
    saved = _SavedFiles()
    changes, changes_omitted = bytearray(), None
    while True:
        kind, size = struct.unpack(">BI", await reader.read(5))
        if not 0 < size <= MAX_FRAME_BYTES or (saved.missing and kind != 5):
            raise RuntimeError("invalid job output frame")
        payload = await reader.read(size)
        match kind:
            case 1 | 2:
                outputs[kind - 1].extend(payload)
            case 3 if size == COMPLETION.size:
                break
            case 4 if size > FILE_HEADER.size:
                saved.begin(payload)
            case 5:
                saved.append(payload)
            case 6 if payload[0] in b"AMD" and size > 1 and b"\0" not in payload:
                changes.extend(payload + b"\0")
            case 7 if size == 1:
                changes_omitted = bool(payload[0])
            case _:
                raise RuntimeError("invalid job output frame")
        if sum(map(len, outputs)) + saved.size + len(changes) > limit:
            raise RuntimeError("job output exceeds its limit")
    (
        token,
        stdout_total,
        stderr_total,
        stdout_size,
        stderr_size,
        files_size,
        files,
        omitted,
        code,
    ) = COMPLETION.unpack(payload)
    received = (len(outputs[0]), len(outputs[1]), saved.size, saved.count)
    if token != nonce or (stdout_size, stderr_size, files_size, files) != received:
        raise RuntimeError("job output capture incomplete")
    archive = saved.close()
    return JobResult(
        sandbox_id=job_id,
        exit_code=code,
        stdout=bytes(outputs[0]),
        stderr=bytes(outputs[1]),
        truncated=(stdout_total, stderr_total) != (stdout_size, stderr_size),
        files=None if omitted else archive,
        files_omitted=bool(omitted) or saved.unsupported_name,
        changes=None if changes_omitted is None else bytes(changes),
        changes_omitted=bool(changes_omitted),
    )


class JobRunner:
    def __init__(self, docker: DockerBackend, receipts: JobReceipts) -> None:
        self.docker, self.receipts = docker, receipts

    async def launch(self, execution: SandboxExecution, identifier: str) -> None:
        record, owner = execution.record, execution.owner
        request, boot = record.request(), owner.boot_id

        async def start() -> None:
            async with execution.lock:
                if not owner._live(record):
                    raise RuntimeError("job start fenced")
                # Survives a lost Docker start acknowledgement. SQL authorizes
                # only once, even if this subsequent journal write is lost.
                record.start_uncertain = True
                owner._changed(record)
                await self.docker.start(identifier)

        async with asyncio.timeout(owner.config.docker_timeout + 1):
            authorized = await self.receipts.authorize(request, boot)
            if not authorized or not await owner.guard.run_start_if_allowed(request, boot, start):
                raise RuntimeError("job start unavailable")
            await self.receipts.started(record.id, boot)
        if not await owner._ready(record):
            raise RuntimeError("job stopped during start")
        self.collect(execution, identifier)

    def collect(self, execution: SandboxExecution, identifier: str) -> None:
        execution.job_task = asyncio.create_task(self._collect(execution, identifier))

    async def _collect(self, execution: SandboxExecution, identifier: str) -> None:
        owner, record = execution.owner, execution.record
        reason = TerminationReason.EXITED
        try:
            result = await self._result(record.id, identifier, record.snapshot.limits.output_bytes)
            await self._complete(owner.boot_id, result)
        except Exception:
            reason = TerminationReason.PROVISIONING_FAILED
        await owner.remove(record.ref, reason)

    async def _result(self, job_id: UUID, identifier: str, limit: int) -> JobResult:
        reads_after_exit = 0
        while True:
            try:
                info = await self.docker.inspect(identifier)
                if info is None:
                    raise RuntimeError("job container disappeared")
                # The log of an exited container cannot grow, only fail to arrive.
                reads_after_exit += not info.running
                result = await captured_result(self.docker.job_log(identifier), job_id, limit)
                if await self.docker.job_exit_code(identifier) != result.exit_code:
                    raise RuntimeError("job exit status unconfirmed")
                return result
            except CaptureInterrupted:
                if reads_after_exit >= MAX_READS_AFTER_EXIT:
                    raise
            except OSError, DockerError, ClientError, TimeoutError:
                pass
            await asyncio.sleep(RETRY_SECONDS)

    async def _complete(self, boot: UUID, result: JobResult) -> None:
        while True:
            try:
                return await self.receipts.complete(boot, result)
            except OSError, InterfaceError, OperationalError, TimeoutError:
                await asyncio.sleep(RETRY_SECONDS)
