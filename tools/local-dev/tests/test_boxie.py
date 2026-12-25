"""Runtime choice, client passthrough and cleanup of a worktree's Boxie."""

import json
import subprocess
from pathlib import Path

import pytest
from local_dev import boxie, command
from local_dev.boxie import BoxieStack
from local_dev.stack import DevError


@pytest.mark.parametrize(
    ("runtimes", "expected"), [({"runc": {}, "runsc": {}}, "runsc"), ({"runc": {}}, "runc")]
)
def test_missing_gvisor_is_announced(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    runtimes: dict[str, object],
    expected: str,
) -> None:
    def output(*args: str) -> str:
        if args[0] == "info":
            return json.dumps({"Runtimes": runtimes, "DockerRootDir": "/data"})
        return "sha256:" + args[-1].rsplit("-", 1)[1]

    monkeypatch.setattr(boxie, "docker_output", output)
    stack = BoxieStack(tmp_path)
    assert stack._environment() == {
        "BOXIE_RUNTIME": expected,
        "BOXIE_DATA_DIR": f"/data/volumes/{stack.project}_data/_data",
        "BOXIE_JOB_IMAGE_ID": "sha256:job",
        "BOXIE_TERMINAL_IMAGE_ID": "sha256:terminal",
    }
    assert ("run only code you trust" in capsys.readouterr().err) == (expected == "runc")


def test_down_removes_jobs_and_boxes_that_compose_does_not_know(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls: list[tuple[str, ...]] = []

    def output(*args: str) -> str:
        calls.append(args)
        return {"ps": "one\ntwo", "volume": "box"}.get(args[0], "")

    def run(_stack: BoxieStack, *args: str, **_: object) -> str:
        calls.append(args)
        return ""

    monkeypatch.setattr(boxie, "docker_output", output)
    monkeypatch.setattr(BoxieStack, "run", run)
    stack = BoxieStack(tmp_path)
    stack.down()
    assert calls == [
        ("stop", "supervisor", "api"),
        ("ps", "-aq", "--filter", f"label=boxie.host={stack.project}"),
        ("rm", "--force", "one", "two"),
        ("volume", "ls", "-q", "--filter", f"label=boxie.host={stack.project}"),
        ("volume", "rm", "box"),
        ("down", "--volumes"),
    ]


def test_client_owns_run_arguments_and_exit_code(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    received: list[str] = []

    def client(_stack: BoxieStack, *args: str) -> int:
        received.extend(args)
        return 3

    monkeypatch.setattr(BoxieStack, "client", client)
    monkeypatch.setattr(command, "repository", lambda _: tmp_path)
    monkeypatch.setattr(command, "docker_ready", lambda **_: subprocess.CompletedProcess([], 0))
    arguments = ["run", "job.sh", "--key", "nightly", "--help"]
    monkeypatch.setattr("sys.argv", ["local-dev", "boxie", *arguments])
    assert command.main() == 3
    assert received == arguments
    monkeypatch.setattr("sys.argv", ["local-dev", "boxie", "status", "--key"])
    with pytest.raises(SystemExit):
        command.main()


def test_a_stopped_stack_is_explained_and_help_needs_none(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def refuse(_stack: BoxieStack, *args: str, **_: object) -> str:
        raise subprocess.CalledProcessError(1, args)

    monkeypatch.setattr(BoxieStack, "run", refuse)
    stack = BoxieStack(tmp_path)
    with pytest.raises(DevError, match="sdev boxie up"):
        stack.client("run", "job.sh")
    monkeypatch.setattr(subprocess, "run", lambda *_, **__: subprocess.CompletedProcess([], 0))
    assert stack.client("run", "--help") == 0
