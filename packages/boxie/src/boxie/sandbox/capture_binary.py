"""Stage the packaged Linux PID 1 programs on the supervisor's shared data volume."""

import gzip
import hashlib
import platform
import stat
from functools import cache
from importlib.resources import files
from pathlib import Path

from boxie.persistence.atomic import atomic_write

JOB_CAPTURE_PATH = "/.boxie-job-capture"
TERMINAL_HOLDER_PATH = "/.boxie-terminal-holder"
JOB_OUTPUT_DIRECTORY = "/workspace/output"
ARCHITECTURES = {"x86_64": "amd64", "amd64": "amd64", "aarch64": "arm64", "arm64": "arm64"}


@cache
def _program(name: str, machine: str) -> tuple[str, bytes]:
    architecture = ARCHITECTURES.get(machine.lower())
    if architecture is None:
        raise RuntimeError(f"unsupported Linux sandbox architecture: {machine}")
    resource = files(__package__).joinpath("capture_bins", f"{name}linux-{architecture}.gz")
    program = gzip.decompress(resource.read_bytes())
    return hashlib.sha256(program).hexdigest(), program


def job_capture_mount(capture_root: Path) -> dict[str, object]:
    return _mount(capture_root / "job-capture", "", JOB_CAPTURE_PATH)


def terminal_holder_mount(capture_root: Path) -> dict[str, object]:
    return _mount(capture_root / "terminal-holder", "terminal-", TERMINAL_HOLDER_PATH)


def _mount(directory: Path, name: str, path: str) -> dict[str, object]:
    digest, program = _program(name, platform.machine())
    # The filename pins existing containers to their exact program across releases.
    target = directory / digest
    try:
        attributes = target.lstat()
        valid = (
            stat.S_ISREG(attributes.st_mode)
            and stat.S_IMODE(attributes.st_mode) == 0o555
            and attributes.st_size == len(program)
            and target.read_bytes() == program
        )
    except FileNotFoundError:
        valid = False
    if not valid:
        atomic_write(target, program, mode=0o555)
    return {"Type": "bind", "Source": str(target), "Target": path, "ReadOnly": True}
