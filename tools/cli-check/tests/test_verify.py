"""Native verification stops when the first tool fails."""

import subprocess
from pathlib import Path

import pytest
from cli_check.command import native_checks


def test_format_failure_stops_verification(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    calls: list[list[str]] = []

    def run(command: list[str], **kwargs: object) -> None:
        assert kwargs["cwd"] == tmp_path and kwargs["check"]
        calls.append(command)
        raise subprocess.CalledProcessError(1, command)

    monkeypatch.setattr(subprocess, "run", run)
    with pytest.raises(subprocess.CalledProcessError):
        native_checks(tmp_path, "echor", json_output=False)
    assert calls == [["cargo", "fmt", "-p", "echor", "--", "--check"]]


def test_gnu_verifier_rejects_directory_mode_mismatch(tmp_path: Path) -> None:
    import shlex
    import shutil

    root = Path(__file__).resolve().parents[3]
    refs, candidates = tmp_path / "references", tmp_path / "candidates"
    refs.mkdir()
    candidates.mkdir()
    names = "cat head tail uniq grep cut comm ls find pwd echo true false mkdir touch timeout stat"
    for name in names.split():
        command = shutil.which(f"g{name}") or shutil.which(name)
        if command is None:
            pytest.skip(f"missing reference utility: {name}")
        (refs / name).symlink_to(command)
        package = name if (root / "buildins" / name / "Cargo.toml").is_file() else f"{name}r"
        binary = candidates / package
        binary.write_text(f'#!/bin/sh\nexec {shlex.quote(command)} "$@"\n')
        binary.chmod(0o755)
    if subprocess.run([refs / "stat", "--version"], capture_output=True).returncode:
        pytest.skip("GNU stat required")
    verify = ["bash", "tools/cli-check/verify-gnu.sh", str(candidates), str(refs)]
    subprocess.run(verify, cwd=root, check=True, capture_output=True)
    mkdir = candidates / ("mkdir" if (root / "buildins/mkdir/Cargo.toml").is_file() else "mkdirr")
    mkdir.write_text(f'#!/bin/sh\n{shlex.quote(str(refs / "mkdir"))} "$@" && chmod 0777 "$1"\n')
    differing = subprocess.run(verify, cwd=root, capture_output=True)
    assert differing.returncode == 1
    assert b"reference-tree.out candidate-tree.out differ" in differing.stdout
