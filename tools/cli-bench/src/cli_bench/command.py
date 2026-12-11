#!/usr/bin/env python3.15
"""Run trusted per-CLI TOML cases with Biggie and hyperfine 2.x."""

import argparse
import filecmp
import json
import math
import os
import platform
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
from collections.abc import Iterator
from contextlib import contextmanager
from datetime import UTC, datetime
from pathlib import Path
from typing import IO, NotRequired, TypedDict, cast

from cli_check.benchmark import Case, Suite, load_suite, require
from cli_check.output import ArgumentParser, emit, failure
from cli_check.workspace import find_root


class Metadata(TypedDict):
    status: str
    started: str
    platform: str
    executables: dict[str, str | None]
    case_references: NotRequired[dict[str, str]]
    binary_bytes: dict[str, int]
    hyperfine_version: str | None
    generate: list[list[str]]
    cases: list[str]
    completed_cases: list[str]
    warmup: int
    runs: int
    timeout: float
    env: dict[str, str]
    error: NotRequired[str]


class Arguments(argparse.Namespace):
    suite: Path
    root: Path | None
    json: bool
    doctor: bool
    candidate: str | None
    baseline: str | None
    reference: str | None
    biggie: str | None
    hyperfine: str
    cases: list[str] | None
    warmup: int
    runs: int
    timeout: float
    output: Path | None
    list: bool


def executable(
    value: str | Path, *, distinct_from: str | None = None, independent: bool = False
) -> str:
    path = Path(value).expanduser()
    found = str(path.absolute()) if "/" in str(value) else shutil.which(str(value))
    require(
        found and Path(found).is_file() and os.access(found, os.X_OK),
        f"executable not found: {value}",
    )
    invocation = Path(cast(str, found)).absolute()
    if distinct_from is not None:
        require(
            not invocation.samefile(distinct_from),
            f"candidate and comparison resolve to the same file: {invocation}",
        )
        if independent:
            require(
                not filecmp.cmp(invocation, distinct_from, shallow=False),
                f"candidate and independent reference have identical contents: {invocation}",
            )
    return str(invocation)


def execute(
    command: str | list[str],
    *,
    timeout: float,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
    shell: bool = False,
    stdin: IO[bytes] | int | None = None,
    stdout: IO[bytes] | int | None = None,
    stderr: IO[bytes] | int | None = None,
    check: bool = True,
) -> int:
    """Bound a subprocess and kill its process group on timeout or interruption."""
    with subprocess.Popen(
        command,
        cwd=cwd,
        env=env,
        shell=shell,
        stdin=stdin,
        stdout=stdout,
        stderr=stderr,
        start_new_session=True,
    ) as process:
        try:
            returncode = process.wait(timeout=timeout)
        except BaseException:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.wait()
            raise
    if check and returncode:
        raise subprocess.CalledProcessError(returncode, command)
    return returncode


@contextmanager
def fixture_process(cases: list[Case]) -> Iterator[int | None]:
    if not any(case.get("append_fixture_pid", False) for case in cases):
        yield None
        return
    with subprocess.Popen(
        [sys.executable, "-I", "-S", "-c", "import sys; sys.stdin.buffer.read(1)"],
        stdin=subprocess.PIPE,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    ) as child:
        try:
            yield child.pid
            require(child.poll() is None, "benchmark fixture process exited during the run")
        finally:
            if child.stdin is not None:
                child.stdin.close()
            try:
                child.wait(timeout=1)
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait()


def version(path: str, timeout: float) -> str | None:
    with tempfile.TemporaryFile() as output:
        returncode = execute(
            [path, "--version"],
            stdin=subprocess.DEVNULL,
            stdout=output,
            stderr=subprocess.DEVNULL,
            timeout=min(5, timeout),
            check=False,
        )
        output.seek(0)
        return output.read(4096).decode("utf-8", "replace").strip() if returncode == 0 else None


def bounded_output(command: list[str], limit: int) -> list[str]:
    pipeline = (
        'bytes=$1; shift; "$@" | /usr/bin/head -c "$bytes"; '
        'status=("${PIPESTATUS[@]}"); [[ ${status[0]} == 141 && ${status[1]} == 0 ]]'
    )
    return ["/bin/bash", "-c", pipeline, "cli-bench", str(limit), *command]


def require_hyperfine_2(installed: str | None) -> None:
    require(installed and installed.startswith("hyperfine 2."), "hyperfine 2.x is required")


def preflight(
    case: Case,
    commands: list[list[str]],
    work: Path,
    captures: Path,
    env: dict[str, str],
    timeout: float,
    progress: int | None = None,
) -> None:
    outputs = []
    for index, command in enumerate(commands):
        if "prepare" in case:
            execute(
                case["prepare"], shell=True, cwd=work, env=env, timeout=timeout, stdout=progress
            )
        output = captures / f"{case['name']}-{index}.stdout"
        error = captures / f"{case['name']}-{index}.stderr"
        source = work / case["stdin"] if "stdin" in case else Path(os.devnull)
        with source.open("rb") as stdin, output.open("wb") as stdout, error.open("wb") as stderr:
            returncode = execute(
                command,
                stdin=stdin,
                stdout=stdout,
                stderr=stderr,
                cwd=work,
                env=env,
                timeout=timeout,
                check=False,
            )
        if returncode != case.get("expected_exit", 0):
            with error.open("rb") as diagnostic:
                detail = diagnostic.read(4096).decode("utf-8", "replace")
            raise ValueError(
                f"{case['name']}: {command[0]} exited {returncode}, "
                f"expected {case.get('expected_exit', 0)}\n{detail}"
            )
        if "stdout_prefix_bytes" in case:
            require(
                output.stat().st_size == case["stdout_prefix_bytes"],
                f"{case['name']}: incomplete stdout prefix",
            )
        if "check" in case:
            execute(
                case["check"],
                shell=True,
                cwd=work,
                env=env | {"CLI_BENCH_STDOUT": str(output)},
                timeout=timeout,
                stdout=progress,
            )
        outputs.append(output)
    if len(outputs) == 2:
        require(
            filecmp.cmp(outputs[0], outputs[1], shallow=False),
            f"{case['name']}: candidate and baseline stdout differ",
        )


def validate_report(path: Path, commands: list[str], runs: int, expected: int) -> None:
    with path.open(encoding="utf-8") as source:
        report: object = json.load(source)
    require(
        isinstance(report, dict) and report.get("schema_version") == 2,
        "expected hyperfine JSON schema 2",
    )
    results = cast(dict[str, object], report).get("results")
    require(
        isinstance(results, list) and len(results) == len(commands),
        "hyperfine report has incomplete results",
    )
    for result, command in zip(cast(list[object], results), commands, strict=False):
        require(
            isinstance(result, dict) and result.get("command") == command,
            "hyperfine report command mismatch",
        )
        samples = cast(dict[str, object], result).get("measurements")
        require(
            isinstance(samples, list) and len(samples) == runs,
            "hyperfine report has incomplete measurements",
        )
        require(
            all(
                isinstance(sample, dict)
                and type(sample.get("exit_code")) is int
                and sample["exit_code"] == expected
                for sample in cast(list[object], samples)
            ),
            "hyperfine measured an unexpected exit code",
        )


def workspace_root(args: Arguments) -> Path:
    if args.root:
        return args.root.resolve()
    try:
        return find_root(args.suite.resolve().parent)
    except ValueError:
        return Path.cwd()


def comparison_for_case(args: Arguments, suite: Suite, case: Case) -> str | None:
    return args.baseline or args.reference or case.get("reference", suite.get("reference"))


def requested_executables(
    args: Arguments, root: Path, suite: Suite | None
) -> dict[str, str | Path]:
    requested: dict[str, str | Path] = {"hyperfine": args.hyperfine}
    if suite is None:
        return requested
    release = root / "target/release"
    requested["candidate"] = args.candidate or release / suite["binary"]
    if suite.get("generate"):
        requested["biggie"] = args.biggie or release / "biggie"
    seen_references: set[str] = set()
    for case in suite["cases"]:
        if args.cases and case["name"] not in args.cases:
            continue
        comparison = comparison_for_case(args, suite, case)
        if comparison is not None and comparison not in seen_references:
            seen_references.add(comparison)
            key = "comparison" if "reference" not in case else f"comparison:{case['name']}"
            requested[key] = comparison
    return requested


def run(args: Arguments, suite: Suite, cases: list[Case]) -> Path:
    root = workspace_root(args)
    requested = requested_executables(args, root, suite)
    candidate = executable(requested["candidate"])
    other = args.baseline or args.reference or suite.get("reference")
    comparisons = {
        case["name"]: executable(reference, distinct_from=candidate, independent=not args.baseline)
        for case in cases
        if (reference := comparison_for_case(args, suite, case)) is not None
    }
    biggie = executable(requested["biggie"]) if "biggie" in requested else None
    hyperfine = executable(requested["hyperfine"])
    stamp = datetime.now(UTC).strftime("%Y%m%dT%H%M%S.%fZ")
    output = (args.output or root / "target/benchmarks" / f"{suite['binary']}-{stamp}").resolve()
    output.mkdir(parents=True, exist_ok=False)
    metadata: Metadata = {
        "status": "running",
        "started": stamp,
        "platform": platform.platform(),
        "executables": {
            "candidate": candidate,
            "baseline": next(
                (
                    comparisons[case["name"]]
                    for case in cases
                    if other and comparison_for_case(args, suite, case) == other
                ),
                None,
            ),
            "biggie": biggie,
            "hyperfine": hyperfine,
        },
        "binary_bytes": {"candidate": Path(candidate).stat().st_size},
        "hyperfine_version": None,
        "generate": suite.get("generate", []),
        "cases": [case["name"] for case in cases],
        "completed_cases": [],
        "warmup": args.warmup,
        "runs": args.runs,
        "timeout": args.timeout,
        "env": {
            "LC_ALL": "C",
            "TZ": "UTC",
            "SANCTUARY_LOG_LEVEL": "off",
            "SANCTUARY_LOG_STDERR": "off",
        }
        | suite.get("env", {}),
    }

    if any("reference" in case for case in cases):
        metadata["case_references"] = comparisons
    shared = metadata["executables"]["baseline"]
    if shared is not None:
        metadata["binary_bytes"]["baseline" if args.baseline else "reference"] = (
            Path(shared).stat().st_size
        )
    for name, path in comparisons.items():
        if path != shared:
            metadata["binary_bytes"][f"reference:{name}"] = Path(path).stat().st_size

    def save_metadata() -> None:
        (output / "metadata.json").write_text(
            json.dumps(metadata, indent=2) + "\n", encoding="utf-8"
        )

    save_metadata()
    try:
        shutil.copyfile(args.suite, output / "suite.toml")
        hyperfine_version = version(hyperfine, args.timeout)
        metadata["hyperfine_version"] = hyperfine_version
        require_hyperfine_2(hyperfine_version)
        env = (
            os.environ | metadata["env"] | {"CLI_BENCH_SUITE_DIR": str(args.suite.resolve().parent)}
        )
        with (
            tempfile.TemporaryDirectory(prefix="cli-bench-") as temporary_name,
            fixture_process(cases) as fixture_pid,
        ):
            temporary = Path(temporary_name).resolve()
            work, staging, captures = [
                temporary / name for name in ("work", "reports", "preflight")
            ]
            for directory in (work, staging, captures):
                directory.mkdir()
            for recipe in suite.get("generate", []):
                execute(
                    [cast(str, biggie), *recipe],
                    cwd=work,
                    env=env,
                    timeout=args.timeout,
                    stdout=sys.stderr.fileno() if args.json else None,
                )
            for case in cases:
                print(
                    f"Benchmarking {case['name']}",
                    flush=True,
                    file=sys.stderr if args.json else sys.stdout,
                )
                commands = [[candidate, *case["args"]]]
                baseline = comparisons.get(case["name"])
                if baseline:
                    reference_args = (
                        case["args"] if args.baseline else case.get("reference_args", case["args"])
                    )
                    commands.insert(0, [baseline, *reference_args])
                if fixture_pid is not None and case.get("append_fixture_pid", False):
                    for command in commands:
                        command.append(str(fixture_pid))
                prefix = case.get("stdout_prefix_bytes")
                probes = commands
                if prefix is not None:
                    probe = str(Path(__file__).with_name("bounded_probe.py"))
                    probes = [
                        [sys.executable, probe, str(prefix), *command] for command in commands
                    ]
                preflight(
                    case,
                    probes,
                    work,
                    captures,
                    env,
                    args.timeout,
                    sys.stderr.fileno() if args.json else None,
                )
                if prefix is not None:
                    commands = [bounded_output(command, prefix) for command in commands]
                shell_commands = [shlex.join(command) for command in commands]
                json_path, markdown_path = (
                    staging / f"{case['name']}.json",
                    staging / f"{case['name']}.md",
                )
                invocation = [
                    hyperfine,
                    "--shell=none",
                    "--output=null" if "stdout_prefix_bytes" in case else "--output=pipe",
                    "--warmup",
                    str(args.warmup),
                    "--runs",
                    str(args.runs),
                    "--export-json",
                    str(json_path),
                    "--export-markdown",
                    str(markdown_path),
                ]
                if "stdin" in case:
                    invocation += ["--input", str(work / case["stdin"])]
                if "prepare" in case:
                    invocation += ["--prepare", case["prepare"]]
                expected = case.get("expected_exit", 0)
                if expected:
                    invocation += [f"--ignore-failure={expected}"]
                if baseline:
                    invocation += ["--command-name", "baseline" if args.baseline else "reference"]
                invocation += ["--command-name", "candidate", "--", *shell_commands]
                execute(
                    invocation,
                    cwd=work,
                    env=env,
                    timeout=args.timeout,
                    stdout=sys.stderr.fileno() if args.json else None,
                )
                validate_report(json_path, shell_commands, args.runs, expected)
                require(
                    markdown_path.is_file() and markdown_path.stat().st_size,
                    "hyperfine Markdown export is missing or empty",
                )
                for report in (json_path, markdown_path):
                    shutil.copyfile(report, output / report.name)
                metadata["completed_cases"].append(case["name"])
                save_metadata()
        metadata["status"] = "complete"
    except (Exception, KeyboardInterrupt) as error:
        metadata.update({"status": "failed", "error": str(error) or "interrupted"})
        raise
    finally:
        save_metadata()
    if not args.json:
        print(f"Results: {output}")
    return output


def doctor(args: Arguments, suite: Suite | None) -> int:
    root = workspace_root(args)
    checks: list[dict[str, object]] = []
    candidate = None
    for name, value in requested_executables(args, root, suite).items():
        try:
            path = executable(
                value,
                distinct_from=candidate if name.partition(":")[0] == "comparison" else None,
                independent=not args.baseline,
            )
            if name == "candidate":
                candidate = path
            if name == "hyperfine":
                require_hyperfine_2(version(path, args.timeout))
            checks.append({"name": name, "ok": True, "path": path})
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            checks.append({"name": name, "ok": False, "message": str(error)})
    ok = all(check["ok"] for check in checks)
    data = {
        "version": "0.1.0",
        "mode": "local",
        "auth": "not_required",
        "root": str(root),
        "checks": checks,
    }
    if args.json:
        emit(data, ok=ok)
    else:
        for check in checks:
            print(f"{check['name']}: {check.get('path', check.get('message'))}")
    return 0 if ok else 1


def main() -> int:
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("suite", type=Path, help="TOML suite, or doctor to check dependencies")
    parser.add_argument("--root", type=Path, help="workspace for default executable/report paths")
    parser.add_argument("--json", action="store_true", help="emit structured results and errors")
    parser.add_argument(
        "--doctor", action="store_true", help="check suite dependencies without executing cases"
    )
    parser.add_argument("--version", action="version", version="%(prog)s 0.1.0")
    parser.add_argument(
        "--candidate", help="candidate executable (default: target/release/<binary>)"
    )
    comparison = parser.add_mutually_exclusive_group()
    comparison.add_argument("--baseline", help="previous executable, using candidate arguments")
    comparison.add_argument("--reference", help="override the suite's system reference executable")
    parser.add_argument("--biggie", help="generator executable (default: target/release/biggie)")
    parser.add_argument("--hyperfine", default="hyperfine", help="hyperfine 2.x executable")
    parser.add_argument("--case", action="append", dest="cases", help="select a case (repeatable)")
    parser.add_argument("--warmup", type=int, default=3)
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument(
        "--timeout",
        type=float,
        default=300,
        help="seconds per generator, hook, preflight or complete hyperfine case (default: 300)",
    )
    parser.add_argument(
        "--output",
        type=Path,
        help="new report directory (default: target/benchmarks/<binary>-<timestamp>)",
    )
    parser.add_argument("--list", action="store_true", help="list cases without running tools")
    args = parser.parse_args(namespace=Arguments())
    try:
        require(
            math.isfinite(args.timeout) and args.timeout > 0,
            "timeout must be a finite positive number of seconds",
        )
        require(
            args.warmup >= 0 and args.runs > 0,
            "warmup must be nonnegative and runs must be positive",
        )
        if args.suite == Path("doctor"):
            return doctor(args, None)
        suite = load_suite(args.suite)
        if "platforms" in suite and not args.list:
            supported = suite["platforms"]
            require(
                sys.platform in supported,
                f"{suite['binary']} workload requires {' or '.join(supported)}",
            )
        if args.doctor:
            return doctor(args, suite)
        names = {case["name"] for case in suite["cases"]}
        require(
            not (set(args.cases or []) - names),
            f"unknown cases: {sorted(set(args.cases or []) - names)}",
        )
        cases = [case for case in suite["cases"] if not args.cases or case["name"] in args.cases]
        if args.list:
            if args.json:
                emit({"binary": suite["binary"], "cases": cases})
            else:
                print("\n".join(case["name"] for case in cases))
        else:
            output = run(args, suite, cases)
            if args.json:
                emit(
                    {
                        "output": str(output),
                        "metadata": str(output / "metadata.json"),
                        "completed_cases": [case["name"] for case in cases],
                    }
                )
        return 0
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        if args.json:
            failure("operation", str(error))
        else:
            print(f"cli-bench: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        if args.json:
            failure("interrupted", "interrupted")
        else:
            print("cli-bench: interrupted", file=sys.stderr)
        return 130


if __name__ == "__main__":
    sys.exit(main())
