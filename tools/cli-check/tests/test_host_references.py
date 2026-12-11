import json
import runpy
import subprocess
import sys
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[1] / "verify-host-references.py"


def catalog(root: Path, binary: str, platform: str, program: str = "/bin/sh") -> Path:
    path = root / binary / "tests/cases.toml"
    path.parent.mkdir(parents=True)
    path.write_text(
        f"binary='{binary}'\nreference='system'\n"
        f"[references.system]\nprogram='{program}'\nplatform='{platform}'\n"
    )
    return path


@pytest.mark.parametrize(("platform", "host"), [("linux", "linux"), ("darwin", "macos")])
def test_reports_results_once_per_catalog(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    platform: str,
    host: str,
) -> None:
    monkeypatch.setattr(sys, "platform", platform)
    binaries = tmp_path / "bin"
    selected = catalog(tmp_path, "one", host)
    skipped = catalog(tmp_path, "two", "other", "/missing-foreign-program")
    calls = []

    def compare(
        command: list[str], *, stdout: int, text: bool, check: bool
    ) -> subprocess.CompletedProcess[str]:
        calls.append(command)
        count = 3 if str(selected) in command else 0
        data = {"selection": {"matched": count, "selected": count, "skipped": 2}}
        return subprocess.CompletedProcess(command, 0, json.dumps({"data": data}))

    monkeypatch.setattr(subprocess, "run", compare)
    runpy.run_path(str(SCRIPT))["main"](binaries, tmp_path)
    assert calls == [
        [
            str(binaries / "cli-testing"),
            "--suite",
            str(path),
            "compare",
            "--host-references",
            "--candidate",
            str(binaries / binary),
            "--json",
        ]
        for path, binary in [(selected, "one"), (skipped, "two")]
    ]
    assert f"{host}: 3/3 matched, 4 skipped" in capsys.readouterr().out


@pytest.mark.parametrize("nonexecutable", [False, True])
def test_validates_declared_host_prerequisites(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    nonexecutable: bool,
) -> None:
    monkeypatch.setattr(sys, "platform", "linux")
    reference = tmp_path / "unavailable"
    if nonexecutable:
        reference.touch(mode=0o600)
    catalog(tmp_path, "demo", "linux", str(reference))
    with pytest.raises(SystemExit, match="unavailable linux reference system"):
        runpy.run_path(str(SCRIPT))["main"](tmp_path, tmp_path)


@pytest.mark.parametrize("with_catalog", [False, True])
def test_reports_an_empty_run(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, with_catalog: bool
) -> None:
    if with_catalog:
        catalog(tmp_path, "demo", "other")
    data = {"selection": {"matched": 0, "selected": 0, "skipped": 2}}
    result = subprocess.CompletedProcess(["cli-testing"], 0, json.dumps({"data": data}))
    monkeypatch.setattr(subprocess, "run", lambda *args, **kwargs: result)
    with pytest.raises(SystemExit, match=r"no automatic .* reference cases matched"):
        runpy.run_path(str(SCRIPT))["main"](tmp_path, tmp_path)


def test_comparison_failure_preserves_case_and_replay_command(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    catalog(tmp_path, "demo", "linux")
    result = subprocess.CompletedProcess(["cli-testing"], 1, '{"data":{"cases":[{"id":"bad"}]}}')
    monkeypatch.setattr(subprocess, "run", lambda *args, **kwargs: result)
    with pytest.raises(SystemExit, match=r"comparison failed.*compare --host-references"):
        runpy.run_path(str(SCRIPT))["main"](tmp_path, tmp_path)
    assert '"id":"bad"' in capsys.readouterr().err
