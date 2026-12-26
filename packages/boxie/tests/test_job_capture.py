"""Only a complete capture and matching Docker exit code may publish a job result."""

import asyncio
import io
import os
import struct
import zipfile
from base64 import b64encode
from collections.abc import AsyncIterator, Iterable
from contextlib import asynccontextmanager
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any
from unittest.mock import AsyncMock, Mock
from uuid import uuid4

import pytest
from aiodocker import Docker
from aiodocker.containers import DockerContainer
from aiohttp import ClientPayloadError
from boxie.domain.models import ProfileSnapshot, SandboxLimits, TerminationReason
from boxie.persistence.models import JobResult
from boxie.sandbox.docker import DockerBackend, container_config
from boxie.sandbox.execution import job
from boxie.sandbox.execution.job import CaptureInterrupted, JobRunner, captured_result
from boxie_test_support.dependencies import POSTGRES_IMAGE

COOKIE = bytes(range(16))


async def log(chunks: Iterable[bytes]) -> AsyncIterator[str]:
    for chunk in chunks:
        yield chunk.decode()


def encode(wire: bytes) -> bytes:
    return b64encode(wire) + b"\n"


def frame(kind: int, payload: bytes) -> bytes:
    return struct.pack(">BI", kind, len(payload)) + payload


def file(name: bytes, content: bytes, executable: bool = False) -> bytes:
    header = frame(4, struct.pack(">BQ", executable, len(content)) + name)
    return header + (frame(5, content) if content else b"")


def completion(
    out: tuple[int, int],
    err: tuple[int, int],
    code: int,
    *,
    files: tuple[int, int] = (0, 0),
    omitted: bool = False,
    cookie: bytes = COOKIE,
) -> bytes:
    return frame(
        3,
        struct.pack(
            ">16sQQQQQIBB",
            cookie,
            out[1],
            err[1],
            out[0],
            err[0],
            files[1],
            files[0],
            omitted,
            code,
        ),
    )


def test_capture_requires_every_byte_of_the_authenticated_completion() -> None:
    async def exercise() -> None:
        identifier = uuid4()
        output = b"BXJ2" + COOKIE + frame(2, b"err") + frame(1, b"ou")
        wire = encode(output + completion((2, 4), (3, 3), 7))
        for cut in range(len(wire) - 1):
            with pytest.raises(CaptureInterrupted):
                await captured_result(log([wire[:cut]]), identifier, 5)
        # Losing a whole earlier frame, an old completion, and mismatched
        # per-stream accounting each invalidate even a fully received end.
        for invalid in (
            b"BXJ2" + COOKIE + frame(1, b"ou") + completion((2, 4), (3, 3), 7),
            output + completion((2, 4), (3, 3), 7, cookie=b"X" * 16),
            output + completion((3, 3), (2, 4), 7),
        ):
            with pytest.raises(RuntimeError, match="incomplete"):
                await captured_result(log([encode(invalid)]), identifier, 5)
        with pytest.raises(RuntimeError, match="exceeds"):
            await captured_result(log([wire]), identifier, 4)
        result = await captured_result(log(bytes([byte]) for byte in wire), identifier, 5)
        assert (result.exit_code, result.stderr, result.stdout, result.truncated) == (
            7,
            b"err",
            b"ou",
            True,
        )
        silent = await captured_result(
            log([encode(b"BXJ2" + COOKIE + completion((0, 0), (0, 0), 0))]), identifier, 5
        )
        assert (silent.exit_code, silent.stdout, silent.stderr, silent.truncated) == (
            0,
            b"",
            b"",
            False,
        )
        assert silent.files is None and not silent.files_omitted

    asyncio.run(exercise())


def test_a_dry_run_reports_changes_within_the_output_limit() -> None:
    async def capture(body: bytes, limit: int = 64) -> JobResult:
        end = completion((0, 0), (0, 0), 0)
        return await captured_result(log([encode(b"BXJ2" + COOKIE + body + end)]), uuid4(), limit)

    async def exercise() -> None:
        body = frame(6, b"Anew/") + frame(6, b"Dold\xff")
        result = await capture(body + frame(7, b"\0"))
        assert (result.changes, result.changes_omitted) == (b"Anew/\0Dold\xff\0", False)
        assert (await capture(frame(7, b"\1"))).changes_omitted
        assert (await capture(frame(7, b"\0"))).changes == b""
        assert (await capture(b"")).changes is None
        with pytest.raises(RuntimeError, match="exceeds"):
            await capture(body, 11)
        for invalid in (b"A", b"Xname", b"Aa\0b"):
            with pytest.raises(RuntimeError, match="invalid job output frame"):
                await capture(frame(6, invalid))

    asyncio.run(exercise())


def test_saved_files_are_complete_or_absent() -> None:
    async def capture(body: bytes, count: int, size: int, *, omitted: bool = False) -> JobResult:
        end = completion((0, 0), (0, 0), 0, files=(count, size), omitted=omitted)
        return await captured_result(log([encode(b"BXJ2" + COOKIE + body + end)]), uuid4(), 64)

    async def exercise() -> None:
        body = file(b"a/run", b"\0data", executable=True) + file("é".encode(), b"")
        result = await capture(body, 2, 5)
        assert result.files is not None and not result.files_omitted
        with zipfile.ZipFile(io.BytesIO(result.files)) as archive:
            assert archive.testzip() is None and archive.namelist() == ["a/run", "é"]
            assert archive.read("a/run") == b"\0data"
            modes = [info.external_attr >> 16 for info in archive.infolist()]
            assert modes == [0o100755, 0o100644]
        partial = await capture(body, 2, 5, omitted=True)
        assert partial.files is None and partial.files_omitted
        unnameable = await capture(file(b"\xff", b"x"), 1, 1)
        assert unnameable.files is None and unnameable.files_omitted
        for name in (b"/etc/passwd", b"../up", b"a//b", b"."):
            with pytest.raises(RuntimeError, match="invalid job file name"):
                await capture(file(name, b"x"), 1, 1)
        with pytest.raises(RuntimeError, match="invalid job output frame"):
            await capture(frame(4, struct.pack(">BQ", 0, 9) + b"short") + frame(1, b"x"), 1, 9)
        with pytest.raises(RuntimeError, match="incomplete"):
            await capture(body, 3, 5)

    asyncio.run(exercise())


@pytest.mark.parametrize("complete", [True, False], ids=["helper-aborted", "log-ended"])
def test_docker_exit_alone_cannot_publish_a_result(
    complete: bool, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(job, "RETRY_SECONDS", 0)

    async def exercise() -> None:
        wire = b"BXJ2" + COOKIE + frame(1, b"one whole frame")
        if complete:
            wire += completion((15, 15), (0, 0), 0)
        docker = Mock(
            job_exit_code=AsyncMock(return_value=137 if complete else 0),
            inspect=AsyncMock(return_value=Mock(running=False)),
            job_log=Mock(side_effect=lambda _: log([encode(wire)])),
        )
        receipts = Mock(complete=AsyncMock())
        execution = Mock()
        execution.owner.remove = AsyncMock()
        execution.record.id = uuid4()
        execution.record.snapshot.limits.output_bytes = 64
        await JobRunner(docker, receipts)._collect(execution, "container")
        receipts.complete.assert_not_awaited()
        execution.owner.remove.assert_awaited_once_with(
            execution.record.ref, TerminationReason.PROVISIONING_FAILED
        )

    asyncio.run(exercise())


def test_collector_rereads_the_log_and_retries_publication(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(job, "RETRY_SECONDS", 0)

    async def exercise() -> None:
        wire = encode(b"BXJ2" + COOKIE + frame(1, b"out") + completion((3, 3), (0, 0), 0))
        docker = Mock(
            job_exit_code=AsyncMock(return_value=0),
            inspect=AsyncMock(
                side_effect=[
                    Mock(running=True),
                    OSError("daemon restarting"),
                    Mock(running=True),
                    Mock(running=False),
                ]
            ),
            job_log=Mock(
                side_effect=[
                    log([wire[:10]]),
                    ClientPayloadError("daemon died while sending the log"),
                    log([wire]),
                ]
            ),
        )
        receipts = Mock(complete=AsyncMock(side_effect=[OSError("database restarting"), None]))
        execution = Mock()
        execution.owner.remove = AsyncMock()
        execution.record.id = uuid4()
        execution.record.snapshot.limits.output_bytes = 64
        await JobRunner(docker, receipts)._collect(execution, "container")
        assert receipts.complete.await_count == 2
        assert receipts.complete.await_args.args[1].stdout == b"out"
        execution.owner.remove.assert_awaited_once_with(
            execution.record.ref, TerminationReason.EXITED
        )

    asyncio.run(exercise())


def test_a_job_in_a_box_keeps_its_output_apart(tmp_path: Path) -> None:
    profile = ProfileSnapshot(
        "batch", "1" * 64, POSTGRES_IMAGE, ("/bin/true",), {}, "/opt/artifact", SandboxLimits()
    )
    box = {"Type": "volume", "Source": "box", "Target": "/workspace"}
    outputs = []
    for workspace in (None, box):
        config = container_config(
            profile,
            tmp_path,
            {},
            terminal=False,
            capture_root=tmp_path,
            deadline=datetime.now(UTC) + timedelta(seconds=60),
            workspace=None if workspace is None else [workspace],
        )
        host, output = config["HostConfig"], config["Entrypoint"][3]
        assert f"BOXIE_OUTPUT={output}" in config["Env"]
        assert ("BOXIE_BOX=1" in config["Env"]) == (box in host["Mounts"]) == (workspace == box)
        assert ("/workspace" in host["Tmpfs"]) == (workspace is None)
        assert ("/output" in host["Tmpfs"]) == (workspace == box)
        outputs.append(output)
    assert outputs == ["/workspace/output", "/output"]


@asynccontextmanager
async def native_job(
    root: Path,
    argv: tuple[str, ...],
    *,
    output_bytes: int = 64,
    seconds: int = 60,
    workspace: list[dict[str, Any]] | None = None,
) -> AsyncIterator[tuple[DockerBackend, DockerContainer]]:
    artifact = root / "artifact"
    artifact.mkdir()
    profile = ProfileSnapshot(
        "batch",
        "1" * 64,
        POSTGRES_IMAGE,
        argv,
        {},
        "/opt/artifact",
        SandboxLimits(output_bytes=output_bytes),
    )
    config = container_config(
        profile,
        artifact,
        {},
        terminal=False,
        capture_root=root,
        deadline=datetime.now(UTC) + timedelta(seconds=seconds),
        workspace=workspace,
    )
    config["HostConfig"]["Runtime"] = os.environ.get("BOXIE_JOB_TEST_RUNTIME", "runc")
    async with Docker() as docker:
        backend = DockerBackend(client=docker)
        container = await docker.containers.create(config, name="boxie-capture-test-" + uuid4().hex)
        try:
            await backend.start(container.id)
            yield backend, container
        finally:
            await container.delete(force=True)


@pytest.mark.integration
@pytest.mark.usefixtures("postgres_server")  # Supplies the pinned workload image.
@pytest.mark.parametrize(
    ("argv", "code", "stdout"),
    [
        (("/bin/true",), 0, b""),
        (
            (
                "/bin/sh",
                "-c",
                "if test -r /proc/1/fd/1 || test -w /proc/1/fd/1; then exit 99; fi; "
                "sleep 60 & printf done; exit 7",
            ),
            7,
            b"done",
        ),
    ],
    ids=["silent", "private-proc-and-background-child"],
)
def test_native_helper_clean_exit(
    tmp_path: Path, argv: tuple[str, ...], code: int, stdout: bytes
) -> None:
    async def exercise() -> None:
        async with native_job(tmp_path, argv) as (docker, container), asyncio.timeout(10):
            result = await captured_result(docker.job_log(container.id), uuid4(), 64)
            assert await docker.job_exit_code(container.id) == result.exit_code == code
            assert (result.stdout, result.stderr, result.truncated) == (stdout, b"", False)

    asyncio.run(exercise())


@pytest.mark.integration
@pytest.mark.usefixtures("postgres_server")
@pytest.mark.parametrize("killed", [True, False], ids=["killed", "past-deadline"])
def test_interrupted_native_helper_cannot_complete(tmp_path: Path, killed: bool) -> None:
    async def exercise() -> None:
        async with (
            native_job(
                tmp_path, ("/bin/sh", "-c", "printf x; sleep 60"), seconds=60 if killed else 1
            ) as (docker, container),
            asyncio.timeout(10),
        ):
            if killed:
                await container.kill(signal="KILL")
            with pytest.raises(CaptureInterrupted):
                await captured_result(docker.job_log(container.id), uuid4(), 64)
            assert await docker.job_exit_code(container.id) == (137 if killed else 125)

    asyncio.run(exercise())


@pytest.mark.integration
@pytest.mark.usefixtures("postgres_server")
def test_log_is_bounded_and_can_be_read_again_after_exit(tmp_path: Path) -> None:
    limit = 200_000

    async def exercise() -> None:
        async with (
            native_job(
                tmp_path,
                ("/bin/sh", "-c", "yes | head -c 5000000; printf 'late' >&2"),
                output_bytes=limit,
            ) as (docker, container),
            asyncio.timeout(30),
        ):
            for _ in range(2):
                result = await captured_result(docker.job_log(container.id), uuid4(), limit)
                assert result.stdout == b"y\n" * (limit // 2) and result.stderr == b""
                assert result.truncated and result.exit_code == 0
                assert await docker.job_exit_code(container.id) == 0

    asyncio.run(exercise())


@pytest.mark.integration
@pytest.mark.usefixtures("postgres_server")
@pytest.mark.parametrize(
    ("script", "expected"),
    [
        (
            'cd "$BOXIE_OUTPUT"; mkdir -p a/b empty; printf nested > a/b/file; '
            "printf '#!' > tool; chmod 700 tool; : > blank; "
            "ln -s /etc/passwd link; mkfifo pipe",
            {"a/b/file": b"nested", "blank": b"", "tool": b"#!"},
        ),
        ('head -c 100000 /dev/zero > "$BOXIE_OUTPUT/large"', None),
        ('rmdir "$BOXIE_OUTPUT"; ln -s /etc "$BOXIE_OUTPUT"', None),
        ('printf secret > "$BOXIE_OUTPUT/x"; chmod 000 "$BOXIE_OUTPUT/x"', None),
    ],
    ids=["tree", "too-large", "directory-replaced", "unreadable"],
)
def test_native_helper_saves_regular_files(
    tmp_path: Path, script: str, expected: dict[str, bytes] | None
) -> None:
    limit = 4096

    async def exercise() -> None:
        async with (
            native_job(tmp_path, ("/bin/sh", "-c", script), output_bytes=limit) as (
                docker,
                container,
            ),
            asyncio.timeout(10),
        ):
            result = await captured_result(docker.job_log(container.id), uuid4(), limit)
            assert (result.exit_code, result.stderr) == (0, b"")
            assert result.files_omitted is (expected is None)
            if expected is None:
                assert result.files is None
                return
            assert result.files is not None and len(result.files) <= limit
            with zipfile.ZipFile(io.BytesIO(result.files)) as archive:
                assert {name: archive.read(name) for name in archive.namelist()} == expected
                assert archive.getinfo("tool").external_attr >> 16 & 0o100

    asyncio.run(exercise())


@pytest.mark.integration
@pytest.mark.usefixtures("postgres_server")
@pytest.mark.parametrize(
    ("script", "expected"),
    [
        ("cat same > /dev/null; touch same; printf same > rewritten", set()),
        (
            "printf SAME > same; cp tool t; chmod 700 t; mv -f t tool; rm -r gone; mkdir -p new/deep; : > new/deep/file; "
            "rm swap; mkdir swap; : > swap/in; ln -sf other link; mkfifo pipe; "
            "printf x > \"$(printf 'a\\nb')\"",
            {
                *("Msame", "Mtool", "Dgone/", "Anew/", "Anew/deep/", "Anew/deep/file"),
                *("Mswap/", "Aswap/in", "Mlink", "Apipe", "Aa\nb"),
            },
        ),
        (":", {"M./"}),
        ("mkdir locked; : > locked/file; chmod 000 locked", None),
        ("for i in $(seq 2000); do : > long-file-name-$i; done", None),
        ("cd /; rm -rf /.boxie-original/same; test -e /.boxie-original/same", set()),
    ],
    ids=[
        "unchanged",
        "changes",
        "workspace-mode",
        "unreadable",
        "too-many",
        "original-is-read-only",
    ],
)
def test_native_helper_reports_what_a_dry_run_changed(
    tmp_path: Path, script: str, expected: set[str] | None
) -> None:
    mounts = []
    for name, target in (("before", "/.boxie-original"), ("after", "/workspace")):
        root = tmp_path / name
        (root / "gone").mkdir(parents=True)
        (root / "gone" / "file").touch()
        for file in ("same", "rewritten", "tool", "swap"):
            (root / file).write_text("same")
            (root / file).chmod(0o666)
        (root / "link").symlink_to("same")
        # The sandbox's user owns none of these, whoever runs the test.
        for directory in (root, root / "gone"):
            directory.chmod(0o777)
        if name == "before" and expected == {"M./"}:
            root.chmod(0o755)
        mounts.append(
            {
                "Type": "bind",
                "Source": str(root),
                "Target": target,
                "ReadOnly": name == "before",
            }
        )

    async def exercise() -> None:
        async with (
            native_job(
                tmp_path,
                ("/bin/sh", "-c", f"cd /workspace; {script}"),
                output_bytes=4096,
                workspace=mounts,
            ) as (docker, container),
            asyncio.timeout(20),
        ):
            result = await captured_result(docker.job_log(container.id), uuid4(), 4096)
            assert result.exit_code == 0 and result.changes is not None
            assert result.changes_omitted is (expected is None)
            if expected is not None:
                changes = [change.decode() for change in result.changes.split(b"\0")[:-1]]
                assert sorted(changes) == sorted(expected)

    asyncio.run(exercise())
