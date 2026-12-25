"""Stage read-only files for sandboxes on the supervisor's shared data volume."""

import gzip
import hashlib
import platform
import stat
from collections.abc import Mapping
from functools import cache
from importlib.resources import files
from pathlib import Path

from boxie.persistence.atomic import atomic_write

JOB_CAPTURE_PATH = "/.boxie-job-capture"
TERMINAL_HOLDER_PATH = "/.boxie-terminal-holder"
JOB_OUTPUT_DIRECTORY = "/workspace/output"
BOX_OUTPUT_DIRECTORY = "/output"
BOX_ORIGINAL_DIRECTORY = "/.boxie-original"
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


def system_file_mounts(root: Path, replacements: Mapping[str, str]) -> list[dict[str, object]]:
    """Show a sandbox the operator's files in place of its system files."""
    mounts = []
    for path, text in sorted(replacements.items()):
        content = text.encode()
        digest = hashlib.sha256(content).hexdigest()
        mounts.append(_stage(root / "system-files", digest, content, path, 0o444))
    return mounts


def _mount(directory: Path, name: str, path: str) -> dict[str, object]:
    digest, program = _program(name, platform.machine())
    return _stage(directory, digest, program, path, 0o555)


def _stage(directory: Path, digest: str, content: bytes, path: str, mode: int) -> dict[str, object]:
    # The filename pins existing containers to their exact content across releases.
    target = directory / digest
    try:
        attributes = target.lstat()
        valid = (
            stat.S_ISREG(attributes.st_mode)
            and stat.S_IMODE(attributes.st_mode) == mode
            and attributes.st_size == len(content)
            and target.read_bytes() == content
        )
    except FileNotFoundError:
        valid = False
    if not valid:
        atomic_write(target, content, mode=mode)
    return {"Type": "bind", "Source": str(target), "Target": path, "ReadOnly": True}
