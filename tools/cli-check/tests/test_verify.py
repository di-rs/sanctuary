"""Native verification stops when the first tool fails."""

import shlex
import shutil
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
        native_checks(tmp_path, "echo", "echo", json_output=False)
    assert calls == [["cargo", "fmt", "-p", "echo", "--", "--check"]]


@pytest.fixture
def gnu_verifier(tmp_path: Path) -> tuple[Path, Path, Path, list[str]]:
    root = Path(__file__).resolve().parents[3]
    refs, candidates = tmp_path / "references", tmp_path / "candidates"
    refs.mkdir()
    candidates.mkdir()
    names = (
        "cat head tail uniq grep cut comm ls find pwd echo true false mkdir touch timeout stat "
        "basename dirname link unlink cp ln mv rm truncate yes"
    )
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
    return root, refs, candidates, verify


@pytest.mark.parametrize(
    ("replace", "diagnostic"),
    [
        (
            'if [ "$1" = scratch/source ]; then cp "$2" saved && mv saved "$2"; fi',
            "ln replaced an existing destination without -f",
        ),
        (
            'if [ "$1" = -f ]; then rm "$3" && ln -s source "$3"; exit; fi',
            "ln -f did not create a hard link to the source",
        ),
    ],
)
def test_gnu_verifier_detects_wrong_link_identity(
    gnu_verifier: tuple[Path, Path, Path, list[str]], replace: str, diagnostic: str
) -> None:
    root, refs, candidates, verify = gnu_verifier
    (candidates / "ln").write_text(
        f'#!/bin/sh\n{replace}\nexec {shlex.quote(str(refs / "ln"))} "$@"\n'
    )
    result = subprocess.run(verify, cwd=root, capture_output=True, text=True)
    assert result.returncode == 1
    assert diagnostic in result.stderr


def test_gnu_verifier_rejects_directory_mode_mismatch(
    gnu_verifier: tuple[Path, Path, Path, list[str]],
) -> None:
    root, refs, candidates, verify = gnu_verifier
    subprocess.run(verify, cwd=root, check=True, capture_output=True)
    mkdir = candidates / ("mkdir" if (root / "buildins/mkdir/Cargo.toml").is_file() else "mkdirr")
    mkdir.write_text(f'#!/bin/sh\n{shlex.quote(str(refs / "mkdir"))} "$@" && chmod 0777 "$1"\n')
    differing = subprocess.run(verify, cwd=root, capture_output=True)
    assert differing.returncode == 1
    assert b"reference-tree.out candidate-tree.out differ" in differing.stdout


@pytest.mark.parametrize(
    ("name", "change", "difference"),
    [
        ("cp", "chmod 600 name", "cp-reference.modes"),
        ("mv", "rm second/name", "mv-reference/second"),
    ],
)
def test_gnu_verifier_checks_partial_failure_effects(
    gnu_verifier: tuple[Path, Path, Path, list[str]], name: str, change: str, difference: str
) -> None:
    root, refs, candidates, verify = gnu_verifier
    (candidates / name).write_text(
        f'#!/bin/sh\n{shlex.quote(str(refs / name))} "$@"\nstatus=$?\n'
        f'if [ "$1" = first/name ]; then {change}; fi\nexit "$status"\n'
    )
    result = subprocess.run(verify, cwd=root, capture_output=True, text=True)
    assert result.returncode == 1
    assert difference in result.stdout


@pytest.mark.parametrize("name", ["cat", "mkdir", "touch"])
def test_gnu_verifier_rejects_copied_reference(
    gnu_verifier: tuple[Path, Path, Path, list[str]], name: str
) -> None:
    root, refs, candidates, verify = gnu_verifier
    package = name if (root / "buildins" / name / "Cargo.toml").is_file() else f"{name}r"
    shutil.copyfile(refs / name, candidates / package)
    result = subprocess.run(verify, cwd=root, capture_output=True, text=True)
    assert result.returncode == 1
    assert f"Candidate and reference share an executable: {name}" in result.stderr
