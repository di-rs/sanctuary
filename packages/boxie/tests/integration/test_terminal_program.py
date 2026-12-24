"""The packaged PID 1 program keeps a terminal usable whatever its attachments do."""

import asyncio
import os
import time
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
from boxie.sandbox.capture_binary import terminal_holder_mount
from boxie.sandbox.docker import DockerBackend, TerminalPort
from boxie_test_support.dependencies import POSTGRES_IMAGE, docker

pytestmark = pytest.mark.integration


@asynccontextmanager
async def terminal(root: Path, script: str, seconds: int = 60) -> AsyncIterator[str]:
    mount = terminal_holder_mount(root)
    identifier = docker(
        "create",
        "--interactive",
        "--network=none",
        "--log-driver=none",
        f"--runtime={os.environ.get('BOXIE_JOB_TEST_RUNTIME', 'runc')}",
        f"--volume={mount['Source']}:{mount['Target']}:ro",
        f"--entrypoint={mount['Target']}",
        POSTGRES_IMAGE,
        str(int(time.time()) + seconds),
        "--",
        "/bin/bash",
        "-c",
        script,
    )
    try:
        yield identifier
    finally:
        docker("rm", "--force", identifier)


async def until(attachment: TerminalPort, expected: bytes) -> list[int]:
    output, sequences = b"", []
    async with asyncio.timeout(20):
        while expected not in output:
            frame = await attachment.read()
            assert frame is not None, output
            output += frame.data
            sequences.append(frame.sequence)
    return sequences


async def attach(backend: DockerBackend, identifier: str) -> TerminalPort:
    attachment = await backend.attach(identifier)
    async with asyncio.timeout(20):
        await attachment.sync(0)
    return attachment


def test_two_attachments_share_a_terminal(tmp_path: Path) -> None:
    async def exercise() -> None:
        backend = DockerBackend()
        script = "stty -echo; echo ready; read line; stty size; echo $line; read line"
        try:
            async with terminal(tmp_path, script) as identifier:
                docker("start", identifier)
                first = await attach(backend, identifier)
                await until(first, b"ready")
                second = await attach(backend, identifier)
                readers = [asyncio.create_task(until(first, b"typed"))]
                readers.append(asyncio.create_task(until(second, b"typed")))
                async with asyncio.timeout(10):
                    await asyncio.gather(first.resize(90, 20), second.resize(100, 30))
                await first.write(b"typed\n")
                assert (await readers[0])[-1] == (await readers[1])[-1]
                await first.close()
                await second.close()
        finally:
            await backend.close()

    asyncio.run(exercise())


def test_attachment_that_stops_reading_cannot_outlive_the_deadline(tmp_path: Path) -> None:
    async def exercise() -> None:
        backend = DockerBackend()
        try:
            async with terminal(tmp_path, "yes", seconds=8) as identifier:
                deadline = datetime.now(UTC) + timedelta(seconds=8)
                docker("start", identifier)
                stalled = await attach(backend, identifier)
                await asyncio.sleep(14)
                # Docker reports the exit only after the stalled client has gone.
                await stalled.close()
                assert await asyncio.to_thread(docker, "wait", identifier) == "125"
                finished = docker("inspect", "--format", "{{.State.FinishedAt}}", identifier)
                assert datetime.fromisoformat(finished) < deadline + timedelta(seconds=3)
        finally:
            await backend.close()

    asyncio.run(exercise())


def test_output_continues_after_the_shell_reopens_its_terminal(tmp_path: Path) -> None:
    async def exercise() -> None:
        backend = DockerBackend()
        script = "exec </dev/null >/dev/null 2>&1; sleep 1; echo reopened >/dev/tty; exit 5"
        try:
            async with terminal(tmp_path, script) as identifier:
                docker("start", identifier)
                attachment = await attach(backend, identifier)
                await until(attachment, b"reopened")
                assert await asyncio.to_thread(docker, "wait", identifier) == "5"
                await attachment.close()
        finally:
            await backend.close()

    asyncio.run(exercise())
