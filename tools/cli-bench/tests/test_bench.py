"""Process-level regressions; fixture executables replace external tools only."""

import fcntl
import json
import os
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path

import pytest
from cli_bench.command import fixture_process
from conftest import RUNNER, Bench


def assert_failed_unpublished(bench: Bench, result: subprocess.CompletedProcess[str]) -> None:
    assert result.returncode != 0, result.stdout
    assert not (bench.output / "sample.json").exists()
    assert not (bench.output / "sample.md").exists()
    assert (bench.output / "metadata.json").exists(), result.stderr
    assert (bench.output / "suite.toml").read_bytes() == bench.suite.read_bytes()
    metadata = json.loads((bench.output / "metadata.json").read_text())
    assert metadata["status"] == "failed"


def test_list_does_not_require_any_executables(bench: Bench) -> None:
    bench.write_suite()
    result = subprocess.run(
        [sys.executable, str(RUNNER), str(bench.suite), "--list"], capture_output=True, text=True
    )
    assert result.returncode == 0, result.stderr
    assert result.stdout.splitlines() == ["sample"]
    assert not bench.output.exists()


def test_platform_bound_suite_lists_cases_but_reports_unsupported_host(bench: Bench) -> None:
    other = "darwin" if sys.platform == "linux" else "linux"
    bench.write_suite(top=f'platforms = ["{other}"]')
    assert bench.run_bench("--list").returncode == 0
    for flags in [(), ("--doctor",)]:
        result = bench.run_bench(*flags)
        assert result.returncode == 1
        assert f"workload requires {other}" in result.stderr
    assert not bench.output.exists()


def test_check_compares_captured_stdout_with_suite_fixture(bench: Bench) -> None:
    bench.candidate = bench.executable("candidate", "print('captured')")
    bench.baseline = bench.executable("baseline", "print('captured')")
    fixture = bench.suite.parent / "wanted.txt"
    fixture.write_text("wrong\n")
    bench.write_suite(
        "name = 'matches-snapshot'\nargs = []\n"
        """check = 'cmp "$CLI_BENCH_SUITE_DIR/wanted.txt" "$CLI_BENCH_STDOUT"'"""
    )
    assert bench.run_bench().returncode != 0
    bench.output = bench.root / "confirmed"
    fixture.write_text("captured\n")
    assert bench.run_bench().returncode == 0


def test_generation_stdin_literal_arguments_and_old_binary_comparison(bench: Bench) -> None:
    body = """
with open(os.environ['TRACE'], 'a') as trace:
    trace.write(json.dumps({'argv': sys.argv[1:], 'cwd': os.getcwd(), 'locale': os.environ['LC_ALL'],
        'logging': [os.environ.get('SANCTUARY_LOG_LEVEL'), os.environ.get('SANCTUARY_LOG_STDERR')]}) + '\\n')
sys.stdout.buffer.write(sys.stdin.buffer.read())
"""
    bench.candidate = bench.executable("candidate 'quoted'", body)
    bench.baseline = bench.executable("baseline", body)
    bench.env.update(SANCTUARY_LOG_LEVEL="debug", SANCTUARY_LOG_STDERR="trace")
    bench.write_suite(
        'name = "sample"\nargs = ["space \' $HOME *"]\n'
        'reference_args = ["different BSD arguments"]\nstdin = "input file.txt"',
        'generate = [["input file.txt", "payload"]]\n[env]\nLC_ALL = "C"',
    )
    result = bench.run_bench()
    assert result.returncode == 0, result.stderr
    events = bench.events()
    assert sum("generate" in event for event in events) == 1
    calls = [event for event in events if "argv" in event]
    assert [event["argv"] for event in calls] == [["space ' $HOME *"]] * 2
    assert [event["locale"] for event in calls] == ["C", "C"]
    assert all(event["logging"] == ["off", "off"] for event in events)
    assert all(not Path(event["cwd"]).exists() for event in events)
    engine = next(event["hyperfine"] for event in events if "hyperfine" in event)
    commands = engine[engine.index("--") + 1 :]
    assert [shlex.split(command) for command in commands] == [
        [str(bench.baseline), "space ' $HOME *"],
        [str(bench.candidate), "space ' $HOME *"],
    ]
    assert Path(engine[engine.index("--input") + 1]).name == "input file.txt"
    assert "--output=pipe" in engine
    assert "--shell=none" in engine
    assert (bench.output / "sample.json").is_file()
    assert (bench.output / "suite.toml").read_bytes() == bench.suite.read_bytes()
    assert json.loads((bench.output / "metadata.json").read_text())["status"] == "complete"


def test_reference_override_uses_reference_arguments(bench: Bench) -> None:
    bench.candidate = bench.executable(
        "candidate", "assert sys.argv[1:] == ['candidate']; print('same')"
    )
    bench.baseline = bench.executable("reference", "assert sys.argv[1:] == ['BSD']; print('same')")
    bench.write_suite('name = "sample"\nargs = ["candidate"]\nreference_args = ["BSD"]')
    result = bench.run_bench("--reference", str(bench.baseline), compare=False)
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize("doctor", [True, False])
@pytest.mark.parametrize("copied", [True, False])
@pytest.mark.parametrize("per_case", [True, False])
def test_refuses_candidate_as_its_own_reference(
    bench: Bench, doctor: bool, copied: bool, per_case: bool
) -> None:
    alias = bench.root / "installed"
    if copied:
        shutil.copy2(bench.candidate, alias)
    else:
        alias.hardlink_to(bench.candidate)
    options = ["--doctor"] if doctor else []
    if per_case:
        bench.write_suite(f'name = "sample"\nargs = []\nreference = {json.dumps(str(alias))}')
    else:
        bench.write_suite()
        options += ["--reference", str(alias)]
    result = bench.run_bench(*options, compare=False)
    assert result.returncode == 1
    reason = "identical contents" if copied else "same file"
    assert reason in result.stdout + result.stderr
    assert not bench.events()
    assert not bench.output.exists()


def test_reference_keeps_its_multicall_name(bench: Bench) -> None:
    provider = bench.executable(
        "multicall", "assert sys.argv[0].endswith('/applet'); print('same')"
    )
    applet = bench.root / "applet"
    applet.symlink_to(provider)
    bench.write_suite()
    result = bench.run_bench("--reference", str(applet), compare=False)
    assert result.returncode == 0, result.stderr
    metadata = json.loads((bench.output / "metadata.json").read_text())
    assert metadata["binary_bytes"] == {
        "candidate": bench.candidate.stat().st_size,
        "reference": provider.stat().st_size,
    }


def test_stdin_named_null_is_a_file_not_hyperfine_null_device(bench: Bench) -> None:
    bench.write_suite(
        'name = "sample"\nargs = []\nstdin = "null"', 'generate = [["null", "payload"]]'
    )
    result = bench.run_bench()
    assert result.returncode == 0, result.stderr
    event = next(event for event in bench.events() if "hyperfine" in event)
    engine = event["hyperfine"]
    assert engine[engine.index("--input") + 1] == str(Path(event["cwd"]) / "null")


def test_bounded_output_checks_bytes_and_closed_pipe(bench: Bench) -> None:
    body = (
        "import signal; signal.signal(signal.SIGPIPE, signal.SIG_DFL)\n"
        "while True: os.write(1, sys.argv[1].encode() * 4096)"
    )
    bench.candidate = bench.executable("candidate with spaces", body)
    bench.baseline = bench.executable("reference", body)
    bench.write_suite('name = "sample"\nargs = ["$quoted"]\nstdout_prefix_bytes = 128')
    result = bench.run_bench()
    assert result.returncode == 0, result.stderr
    engine = next(event["hyperfine"] for event in bench.events() if "hyperfine" in event)
    assert "--output=null" in engine
    assert shlex.split(engine[-1])[-2:] == [str(bench.candidate), "$quoted"]


@pytest.mark.parametrize(
    ("body", "diagnostic"),
    [
        ("sys.stdout.write('short')", "exited"),
        ("os.write(1, b'x' * 128); sys.exit(141)", "exited"),
        ("import signal; os.kill(os.getpid(), signal.SIGPIPE)", "exited"),
        (
            "import signal; signal.signal(signal.SIGPIPE, signal.SIG_DFL); "
            "os.kill(os.getpid(), signal.SIGPIPE)",
            "incomplete stdout prefix",
        ),
    ],
)
def test_bounded_output_rejects_premature_exit(bench: Bench, body: str, diagnostic: str) -> None:
    bench.candidate = bench.executable("candidate", body)
    bench.write_suite('name = "sample"\nargs = []\nstdout_prefix_bytes = 128')
    result = bench.run_bench(compare=False)
    assert_failed_unpublished(bench, result)
    assert diagnostic in result.stderr
    assert not any("hyperfine" in event for event in bench.events())


def test_stdout_mismatch_stops_before_timing(bench: Bench) -> None:
    bench.write_suite()
    bench.baseline = bench.executable("different", "print('different')")
    result = bench.run_bench()
    assert_failed_unpublished(bench, result)
    assert "stdout" in result.stderr
    assert not any("hyperfine" in event for event in bench.events())


def test_unexpected_exit_reports_stderr_and_stops_before_timing(bench: Bench) -> None:
    bench.write_suite()
    bench.candidate = bench.executable(
        "failure", "print('specific failure', file=sys.stderr); sys.exit(3)"
    )
    result = bench.run_bench()
    assert_failed_unpublished(bench, result)
    assert "specific failure" in result.stderr
    assert not any("hyperfine" in event for event in bench.events())


def test_prepare_resets_each_preflight_and_check_verifies_effect(bench: Bench) -> None:
    body = "import pathlib; pathlib.Path('created').mkdir(); print('same')"
    bench.candidate = bench.executable("candidate", body)
    bench.baseline = bench.executable("baseline", body)
    bench.write_suite(
        'name = "sample"\nargs = []\nprepare = "rm -rf created"\ncheck = "test -d created"'
    )
    result = bench.run_bench()
    assert result.returncode == 0, result.stderr
    engine = next(event["hyperfine"] for event in bench.events() if "hyperfine" in event)
    assert engine[engine.index("--prepare") + 1] == "rm -rf created"


def test_failed_filesystem_check_stops_before_timing(bench: Bench) -> None:
    bench.write_suite('name = "sample"\nargs = []\ncheck = "test -d missing"')
    result = bench.run_bench()
    assert_failed_unpublished(bench, result)
    assert not any("hyperfine" in event for event in bench.events())


@pytest.mark.parametrize("mode", ["failure", "partial", "wrong-exit"])
def test_failed_partial_or_wrong_exit_reports_are_not_published(bench: Bench, mode: str) -> None:
    bench.write_suite()
    bench.env["FAKE_MODE"] = mode
    assert_failed_unpublished(bench, bench.run_bench())


def test_nonzero_expected_exit_must_match_measured_exit(bench: Bench) -> None:
    bench.write_suite('name = "sample"\nargs = []\nexpected_exit = 1')
    bench.candidate = bench.executable("no-match", "sys.exit(1)")
    result = bench.run_bench(compare=False)
    assert result.returncode == 0, result.stderr
    engine = next(event["hyperfine"] for event in bench.events() if "hyperfine" in event)
    assert "--ignore-failure=1" in engine
    bench.output = bench.root / "wrong-zero"
    bench.env["FAKE_MODE"] = "wrong-exit"
    assert_failed_unpublished(bench, bench.run_bench(compare=False))


@pytest.mark.parametrize(
    "case",
    [
        pytest.param('name = "sample"\nargs = []\nargz = []', id="unknown-field"),
        pytest.param('name = "sample"\nargs = []\nexpected_exit = true', id="boolean-exit"),
        pytest.param('name = "sample"\nargs = []\nstdout_prefix_bytes = 0', id="zero-prefix"),
        pytest.param('name = "sample"\nargs = []\nstdout_prefix_bytes = true', id="boolean-prefix"),
        pytest.param(
            'name = "sample"\nargs = []\nstdout_prefix_bytes = 2\nexpected_exit = 1',
            id="failing-pipeline",
        ),
        pytest.param('name = "sample"\nargs = []\nappend_fixture_pid = 1', id="nonboolean-fixture"),
        pytest.param('name = "../escape"\nargs = []', id="escaping-name"),
        pytest.param('name = "sample"\nargs = []\nstdin = "../escape"', id="escaping-stdin"),
        pytest.param(
            'name = "sample"\nargs = []\n[[cases]]\nname = "sample"\nargs = []',
            id="duplicate-name",
        ),
        pytest.param('name = "metadata"\nargs = []', id="reserved-name"),
    ],
)
def test_invalid_suite_fails_without_running_tools(bench: Bench, case: str) -> None:
    bench.write_suite(case)
    result = bench.run_bench()
    assert result.returncode != 0
    assert not bench.output.exists()
    assert not bench.events()


def test_unknown_selection_fails_without_running_tools(bench: Bench) -> None:
    bench.write_suite()
    assert bench.run_bench("--case", "unknown").returncode != 0
    assert not bench.output.exists()
    assert not bench.events()


def test_live_fixture_pid_is_shared_by_the_reference_candidate_and_timer(bench: Bench) -> None:
    body = """
if sys.argv[1] != 'plain':
    os.kill(int(sys.argv[-1]), 0)
with open(os.environ['TRACE'], 'a') as trace:
    trace.write(json.dumps({'argv': sys.argv[1:]}) + '\\n')
print('same')
"""
    bench.candidate = bench.executable("candidate", body)
    bench.baseline = bench.executable("reference", body + "\n# Independent test double")
    bench.hyperfine = bench.executable(
        "timer",
        f"""import shlex, subprocess
for serialized in sys.argv[sys.argv.index('--') + 1:]:
    subprocess.run(shlex.split(serialized), check=True, stdout=subprocess.DEVNULL)
os.execv({str(bench.hyperfine)!r}, [{str(bench.hyperfine)!r}, *sys.argv[1:]])""",
        version="hyperfine 2.0.0",
    )
    bench.write_suite(
        'name = "first"\nargs = ["candidate flags"]\nreference_args = ["reference flags"]\n'
        'append_fixture_pid = true\n[[cases]]\nname = "second"\nargs = ["again"]\n'
        'append_fixture_pid = true\n[[cases]]\nname = "normal"\nargs = ["plain"]'
    )
    result = bench.run_bench("--reference", str(bench.baseline), compare=False)
    assert result.returncode == 0, result.stderr
    args = [event["argv"] for event in bench.events() if "argv" in event]
    pid = int(args[0][-1])
    assert (
        args
        == [
            ["reference flags", str(pid)],
            ["candidate flags", str(pid)],
        ]
        * 2
        + [["again", str(pid)]] * 4
        + [["plain"]] * 4
    )
    with pytest.raises(ProcessLookupError):
        os.kill(pid, 0)


@pytest.mark.parametrize("error", [KeyboardInterrupt, ValueError])
def test_fixture_process_reaps_the_child_when_the_run_aborts(error: type[BaseException]) -> None:
    with (
        pytest.raises(error),
        fixture_process([{"name": "probe", "args": [], "append_fixture_pid": True}]) as pid,
    ):
        assert pid is not None
        os.kill(pid, 0)
        raise error
    assert pid is not None
    with pytest.raises(ProcessLookupError):
        os.kill(pid, 0)


def test_existing_output_is_not_overwritten(bench: Bench) -> None:
    bench.write_suite()
    bench.output.mkdir()
    sentinel = bench.output / "metadata.json"
    sentinel.write_text("existing")
    result = bench.run_bench()
    assert result.returncode != 0
    assert sentinel.read_text() == "existing"
    assert not bench.events()


@pytest.mark.parametrize(
    "phase", ["generate", "prepare", "preflight", "check", "hyperfine", "version"]
)
def test_timeout_stops_process_tree_and_records_failure(
    bench: Bench, hanging_process: tuple[str, Path], phase: str
) -> None:
    body, lock_path = hanging_process
    hanging = bench.executable("hanging", body, version="hyperfine 2.0.0")
    case, top = 'name = "sample"\nargs = []', ""
    if phase in ("prepare", "check"):
        case += f"\n{phase} = {json.dumps(shlex.quote(str(hanging)))}"
    elif phase == "generate":
        bench.biggie = hanging
        top = 'generate = [["input.txt"]]'
    elif phase == "preflight":
        bench.candidate = hanging
    else:
        bench.hyperfine = hanging
        if phase == "version":
            hanging.write_text(f"#!{sys.executable}\n{body}")
    bench.write_suite(case, top)
    started = time.monotonic()
    result = bench.run_bench("--timeout", "0.5", compare=False)
    assert_failed_unpublished(bench, result)
    metadata = json.loads((bench.output / "metadata.json").read_text())
    assert "timed out" in metadata["error"]
    assert metadata["completed_cases"] == []
    with lock_path.open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
    assert time.monotonic() - started < 4


@pytest.mark.parametrize("timeout", ["0", "-1", "nan", "inf"])
def test_invalid_timeout_fails_without_running_tools(bench: Bench, timeout: str) -> None:
    bench.write_suite()
    result = bench.run_bench("--timeout", timeout)
    assert result.returncode != 0
    assert "timeout must be" in result.stderr
    assert not bench.output.exists()
    assert not bench.events()


def test_only_declared_case_runs_with_native_reference(bench: Bench) -> None:
    bench.write_suite(
        'name = "unpaired"\nargs = []\n[[cases]]\nname = "paired"\nargs = []\n'
        f'reference = {{ darwin = "{bench.baseline}", linux = "{bench.baseline}" }}'
    )
    result = bench.run_bench(compare=False)
    assert result.returncode == 0, result.stderr
    metadata = json.loads((bench.output / "metadata.json").read_text())
    assert metadata["case_references"] == {"paired": str(bench.baseline)}
    assert metadata["binary_bytes"]["reference:paired"] == bench.baseline.stat().st_size
    commands = [
        [
            shlex.split(command)[0]
            for command in event["hyperfine"][event["hyperfine"].index("--") + 1 :]
        ]
        for event in bench.events()
        if "hyperfine" in event
    ]
    assert commands == [[str(bench.candidate)], [str(bench.baseline), str(bench.candidate)]]
