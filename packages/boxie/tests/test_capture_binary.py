"""Each packaged PID 1 program is a native Linux executable on each supported host."""

import hashlib
import platform
import stat
from collections.abc import Callable
from pathlib import Path

import pytest
from boxie.sandbox import capture_binary


@pytest.mark.parametrize(
    ("machine", "elf_machine"), [("x86_64", 62), ("aarch64", 183), ("arm64", 183)]
)
@pytest.mark.parametrize(
    ("stage", "target"),
    [
        (capture_binary.job_capture_mount, "/.boxie-job-capture"),
        (capture_binary.terminal_holder_mount, "/.boxie-terminal-holder"),
    ],
)
def test_mount_stages_verified_executable(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    machine: str,
    elf_machine: int,
    stage: Callable[[Path], dict[str, object]],
    target: str,
) -> None:
    monkeypatch.setattr(platform, "machine", lambda: machine)
    mount = stage(tmp_path)
    source = Path(str(mount["Source"]))
    data = source.read_bytes()
    assert mount == {
        "Type": "bind",
        "Source": str(source),
        "Target": target,
        "ReadOnly": True,
    }
    assert source.parent.parent == tmp_path
    assert data.startswith(b"\x7fELF") and int.from_bytes(data[18:20], "little") == elf_machine
    assert source.name == hashlib.sha256(data).hexdigest()
    assert stat.S_IMODE(source.stat().st_mode) == 0o555
    inode = source.stat().st_ino
    assert stage(tmp_path) == mount
    assert source.stat().st_ino == inode
    source.chmod(0o755)
    source.write_bytes(b"damaged program")
    assert stage(tmp_path) == mount
    assert source.read_bytes() == data and stat.S_IMODE(source.stat().st_mode) == 0o555
