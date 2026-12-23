import os
import subprocess
from pathlib import Path

import pytest

INSTALL = Path(__file__).resolve().parents[2] / ".github/scripts/install-gvisor.sh"


@pytest.mark.parametrize(
    ("download_status", "runtimes", "status"),
    [(0, '{"runc":{},"runsc":{}}', 0), (0, '{"runc":{}}', 1), (22, "", 22)],
)
def test_gvisor_setup_registers_runtime_only_after_key_download(
    tmp_path: Path, download_status: int, runtimes: str, status: int
) -> None:
    log = tmp_path / "commands"
    for command, body in {
        "curl": 'echo fixture-key\nexit "$DOWNLOAD_STATUS"',
        "sudo": 'echo "$*" >> "$COMMAND_LOG"\ncase "$1" in gpg|tee) cat >/dev/null ;; esac',
        "runsc": 'echo "$*" >> "$COMMAND_LOG"',
        "docker": 'echo "$RUNTIMES"',
    }.items():
        executable = tmp_path / command
        executable.write_text("#!/bin/sh\n" + body + "\n")
        executable.chmod(0o755)
    result = subprocess.run(
        ["bash", str(INSTALL)],
        env=os.environ
        | {
            "PATH": f"{tmp_path}:{os.defpath}",
            "COMMAND_LOG": str(log),
            "DOWNLOAD_STATUS": str(download_status),
            "RUNTIMES": runtimes,
        },
        check=False,
        timeout=10,
    )
    assert result.returncode == status
    commands = log.read_text().splitlines()
    for command in (
        "apt-get install -y runsc",
        "runsc install -- --platform=systrap --fdlimit=4096",
        "systemctl restart docker",
    ):
        assert (command in commands) == (download_status == 0)
