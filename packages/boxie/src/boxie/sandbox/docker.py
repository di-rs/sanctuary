"""The only production adapter allowed to open the Docker socket."""

import asyncio
import math
from collections.abc import AsyncIterator
from datetime import datetime
from pathlib import Path
from typing import Any, Protocol

from aiodocker import Docker
from aiodocker.exceptions import DockerError
from aiodocker.stream import Stream
from aiohttp import ClientTimeout
from pydantic import BaseModel, ConfigDict, Field, StrictBool

from boxie.domain.models import ProfileSnapshot
from boxie.sandbox.capture_binary import (
    BOX_ORIGINAL_DIRECTORY,
    BOX_OUTPUT_DIRECTORY,
    JOB_CAPTURE_PATH,
    JOB_OUTPUT_DIRECTORY,
    TERMINAL_HOLDER_PATH,
    job_capture_mount,
    system_file_mounts,
    terminal_holder_mount,
)
from boxie.sandbox.terminal.holder import HeldTerminal
from boxie.sandbox.terminal.replay import OutputFrame


class CreateRejected(Exception):
    """The daemon definitively rejected creation before creating a container."""


class TerminalPort(Protocol):
    async def sync(self, cursor: int) -> tuple[int, tuple[int, int]]: ...
    async def read(self) -> OutputFrame | None: ...
    async def write(self, data: bytes) -> None: ...
    async def resize(self, columns: int, rows: int) -> None: ...
    async def close(self) -> None: ...


class ContainerInfo(BaseModel):
    model_config = ConfigDict(frozen=True, extra="forbid", hide_input_in_errors=True)

    id: str = Field(min_length=1)
    labels: dict[str, str]
    running: StrictBool
    capture_ready: StrictBool = False
    terminal_ready: StrictBool = False
    started: StrictBool = False


def _has_job_capture(data: dict[str, Any]) -> bool:
    entrypoint = data["Config"].get("Entrypoint") or []
    host = data.get("HostConfig", {})
    return (
        # Containers created before saved boxes have no output directory argument. Only a dry
        # run has the original's directory.
        len(entrypoint) in (4, 5, 6)
        and (entrypoint[0], entrypoint[-1]) == (JOB_CAPTURE_PATH, "--")
        and host.get("Init") is False
        and host.get("LogConfig", {}).get("Type") == "local"
        and any(
            mount.get("Type") == "bind"
            and mount.get("Destination") == JOB_CAPTURE_PATH
            and mount.get("RW") is False
            for mount in data.get("Mounts", ())
        )
    )


def _has_terminal_holder(data: dict[str, Any]) -> bool:
    entrypoint = data["Config"].get("Entrypoint") or []
    return entrypoint[:1] == [TERMINAL_HOLDER_PATH] and any(
        mount.get("Type") == "bind"
        and mount.get("Destination") == TERMINAL_HOLDER_PATH
        and mount.get("RW") is False
        for mount in data.get("Mounts", ())
    )


class ExecutionDocker(Protocol):
    async def ready(self) -> bool: ...

    async def inspect(self, identifier: str) -> ContainerInfo | None: ...
    async def create(self, name: str, config: dict[str, Any]) -> None: ...
    async def attach(self, identifier: str) -> TerminalPort: ...
    async def start(self, identifier: str) -> None: ...
    async def delete(self, identifier: str) -> None: ...
    async def close(self) -> None: ...


class DockerStream:
    def __init__(self, stream: Stream) -> None:
        self.stream = stream

    async def read(self) -> bytes:
        message = await self.stream.read_out()
        return b"" if message is None else message.data

    async def write(self, data: bytes) -> None:
        await self.stream.write_in(data)

    async def close(self) -> None:
        await self.stream.close()


class DockerBackend:
    def __init__(self, timeout: float = 20, *, client: Docker | None = None) -> None:
        self.timeout = timeout
        self.client = client

    def _client(self) -> Docker:
        if self.client is None:
            self.client = Docker(timeout=ClientTimeout(total=self.timeout))
        return self.client

    async def ready(self) -> bool:
        await self._client().version()
        return True

    async def create(self, name: str, config: dict[str, Any]) -> None:
        try:
            await self._client().containers.create(config, name=name)
        except DockerError as error:
            if error.status in (400, 404):
                raise CreateRejected from error
            raise

    async def attach(self, name: str) -> TerminalPort:
        container = self._client().containers.container(name)
        stream = container.attach(stdin=True, stdout=True, stderr=True)
        await stream.__aenter__()
        return HeldTerminal(DockerStream(stream))

    async def start(self, name: str) -> None:
        await self._client().containers.container(name).start()

    def job_log(self, identifier: str) -> AsyncIterator[str]:
        """Read a job's whole log from its first byte, then follow it until the job ends."""
        container = self._client().containers.container(identifier)
        return container.log(stdout=True, follow=True)

    async def job_exit_code(self, identifier: str) -> int:
        result = await self._client().containers.container(identifier).wait()
        code = result.get("StatusCode")
        if result.get("Error") or type(code) is not int or code < 0:
            raise RuntimeError("container exit status unavailable")
        return code

    async def inspect(self, name: str) -> ContainerInfo | None:
        try:
            data = await self._client().containers.container(name).show()
        except DockerError as error:
            if error.status == 404:
                return None
            raise
        labels: dict[str, str] = data["Config"]["Labels"] or {}
        return ContainerInfo(
            id=data["Id"],
            labels=labels,
            running=data["State"]["Running"],
            capture_ready=_has_job_capture(data),
            terminal_ready=_has_terminal_holder(data),
            started=data["State"].get("Status") != "created",
        )

    async def delete(self, name: str) -> None:
        async with asyncio.timeout(self.timeout):
            while True:
                try:
                    await self._client().containers.container(name).delete(force=True)
                    return
                except DockerError as error:
                    if error.status == 404:
                        return
                    if error.status != 409:
                        raise
                    await asyncio.sleep(0.1)

    async def delete_volume(self, name: str) -> None:
        volumes: Any = self._client().volumes
        try:
            await (await volumes.get(name)).delete()
        except DockerError as error:
            if error.status != 404:
                raise

    async def close(self) -> None:
        if self.client is not None:
            await self.client.close()
            self.client = None


def container_config(
    snapshot: ProfileSnapshot,
    artifact: Path,
    labels: dict[str, str],
    *,
    terminal: bool = True,
    capture_root: Path | None = None,
    deadline: datetime | None = None,
    runtime: str = "runsc",
    workspace: list[dict[str, Any]] | None = None,
) -> dict[str, Any]:
    limits = snapshot.limits
    config: dict[str, Any] = {
        "Image": snapshot.image_digest,
        "Cmd": list(snapshot.command),
        "Entrypoint": [],
        "User": "65534:65534",
        "WorkingDir": "/workspace",
        "Env": [f"{key}={value}" for key, value in sorted(snapshot.env.items())],
        "Labels": labels,
        "Tty": False,
        "OpenStdin": terminal,
        "AttachStdin": terminal,
        "AttachStdout": True,
        "AttachStderr": True,
        "HostConfig": {
            "AutoRemove": False,
            "Runtime": runtime,
            "LogConfig": {"Type": "none"},
            "NetworkMode": "none",
            "ReadonlyRootfs": True,
            "CapDrop": ["ALL"],
            "SecurityOpt": ["no-new-privileges"],
            "Memory": limits.memory_bytes,
            "MemorySwap": limits.memory_bytes,
            "NanoCpus": limits.cpu_nanos,
            "PidsLimit": limits.pids,
            "Ulimits": [{"Name": "nofile", "Soft": limits.nofile, "Hard": limits.nofile}],
            "Tmpfs": {
                "/workspace": f"rw,nosuid,nodev,noexec,size={limits.workspace_bytes},uid=65534,gid=65534,mode=700",
                "/tmp": f"rw,nosuid,nodev,noexec,size={limits.tmp_bytes},uid=65534,gid=65534,mode=700",
            },
            "Mounts": [
                {
                    "Type": "bind",
                    "Source": str(artifact),
                    "Target": snapshot.artifact_target,
                    "ReadOnly": True,
                }
            ],
        },
    }
    if capture_root is None or deadline is None:
        raise ValueError("a sandbox requires the supervisor data directory and a deadline")
    expires = math.ceil(deadline.timestamp())
    config["HostConfig"]["Init"] = False
    config["HostConfig"]["Mounts"].extend(system_file_mounts(capture_root, snapshot.files))
    directories = [JOB_OUTPUT_DIRECTORY]
    if workspace is not None:
        config["HostConfig"]["Mounts"].extend(workspace)
        config["Env"].append("BOXIE_BOX=1")
        scratch = config["HostConfig"]["Tmpfs"].pop("/workspace")
        if not terminal:
            # What one run hands back must not include files an earlier run left in the box.
            directories = [BOX_OUTPUT_DIRECTORY]
            config["HostConfig"]["Tmpfs"][BOX_OUTPUT_DIRECTORY] = scratch
            if any(mount["Target"] == BOX_ORIGINAL_DIRECTORY for mount in workspace):
                directories.append(BOX_ORIGINAL_DIRECTORY)
    if terminal:
        config["Entrypoint"] = [TERMINAL_HOLDER_PATH, str(expires), "--"]
        config["HostConfig"]["Mounts"].append(terminal_holder_mount(capture_root))
    else:
        config["Entrypoint"] = [
            JOB_CAPTURE_PATH,
            str(limits.output_bytes),
            str(expires),
            *directories,
            "--",
        ]
        config["Env"].append(f"BOXIE_OUTPUT={directories[0]}")
        # Docker keeps the log until the container is deleted, so a later supervisor
        # can read all of it. Capture bounds the bytes; rotation must never drop any.
        config["HostConfig"]["LogConfig"] = {
            "Type": "local",
            "Config": {
                "max-size": str(limits.output_bytes * 2 + 1024 * 1024),
                "max-file": "1",
                "compress": "false",
            },
        }
        config["HostConfig"]["Mounts"].append(job_capture_mount(capture_root))
    return config
