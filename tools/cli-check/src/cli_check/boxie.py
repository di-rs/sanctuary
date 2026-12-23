"""Run packages' own Rust tests as Boxie jobs, one sandbox per package."""

import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path

from cli_check.affected import binary_changes, changed_paths, git
from cli_check.workspace import Package, cargo_selectors, string, strings, table, tables

# Boxie mounts a job's input here. Test programs contain the absolute paths of their package
# and command, so the checkout has to be built at the same place.
SANDBOX_ROOT = Path("/opt/artifact")
SKIPS = Path(__file__).with_name("boxie-skips.toml")
# Boxie runs eight sandboxes at once. Leave room for other work on the same installation.
PARALLEL = 4


@dataclass
class Programs:
    commands: list[Path] = field(default_factory=list)
    tests: list[Path] = field(default_factory=list)


def affected(root: Path, packages: list[Package], base: str, head: str) -> list[str]:
    """Select changed commands, including any whose tests or shared code changed."""
    commands = {
        package.name: package.directory.relative_to(root).as_posix()
        for package in packages
        # The tools need a whole checkout, so they are tested outside Boxie only.
        if package.is_cli and not package.directory.is_relative_to(root / "tools")
    }
    paths = changed_paths(root, base, head)
    selected = set(binary_changes(root, commands, paths, base, head))
    selected |= {
        name
        for name, directory in commands.items()
        if any(path.startswith(directory + "/tests/") for path in paths)
    }
    skips = SKIPS.relative_to(Path(__file__).parents[4]).as_posix()
    if skips in paths:
        merge_base = git(root, "merge-base", base, head).strip()
        existed = git(root, "ls-tree", "--name-only", merge_base, "--", skips)
        before = parse_skips(git(root, "show", f"{merge_base}:{skips}")) if existed else {}
        after = parse_skips(git(root, "show", f"{head}:{skips}"))
        selected |= {name for name in commands if before.get(name) != after.get(name)}
    return sorted(selected)


def parse_skips(content: str) -> dict[str, list[str]]:
    skips: dict[str, list[str]] = {}
    for group in tables(tomllib.loads(content)["skip"]):
        string(group["reason"], "skip.reason")
        for entry in strings(group["tests"], "skip.tests"):
            package, separator, test = entry.partition("::")
            if not separator or not test or test in skips.get(package, []):
                raise ValueError(f"{SKIPS.name}: expected one PACKAGE::TEST, got {entry}")
            skips.setdefault(package, []).append(test)
    return {package: sorted(tests) for package, tests in skips.items()}


def build(root: Path, names: list[str], selectors: dict[str, str]) -> dict[str, Programs]:
    # Cargo would resolve a link and compile the wrong paths in.
    mounted = SANDBOX_ROOT.is_dir() and not SANDBOX_ROOT.is_symlink()
    if not mounted or not SANDBOX_ROOT.samefile(root):
        raise ValueError(
            f"Mount this checkout at {SANDBOX_ROOT} first: "
            f"sudo mkdir -p {SANDBOX_ROOT} && sudo mount --bind {shlex.quote(str(root))} {SANDBOX_ROOT}"
        )
    command = ["cargo", "test", "--locked", "--no-run", "--message-format=json-render-diagnostics"]
    for name in names:
        command += ["-p", selectors[name]]
    # Debug information would make most uploads several times larger.
    environment = {
        **os.environ,
        "CARGO_PROFILE_DEV_DEBUG": "0",
        "CARGO_PROFILE_DEV_STRIP": "symbols",
        "CARGO_TARGET_DIR": str(SANDBOX_ROOT / "target"),
    }
    output = subprocess.run(
        command, cwd=SANDBOX_ROOT, env=environment, stdout=subprocess.PIPE, text=True, check=True
    ).stdout
    return programs(output, names)


def programs(output: str, names: list[str]) -> dict[str, Programs]:
    result = {name: Programs() for name in names}
    for line in output.splitlines():
        message = table(json.loads(line))
        if message.get("reason") != "compiler-artifact" or not message.get("executable"):
            continue
        manifest = Path(string(message["manifest_path"], "manifest_path"))
        name = string(table(tomllib.loads(manifest.read_text())["package"])["name"], "name")
        if name not in result:
            continue
        executable = Path(string(message["executable"], "executable"))
        kind = strings(table(message["target"])["kind"], "kind")
        if table(message["profile"])["test"]:
            result[name].tests.append(executable)
        elif "bin" in kind:
            result[name].commands.append(executable)
    for name, found in result.items():
        if not found.commands or not found.tests:
            raise ValueError(f"Cargo built no command or no tests for {name}")
    return result


def script(directory: str, tests: list[Path], skipped: list[str]) -> str:
    skips = " ".join(f"--skip {shlex.quote(name)}" for name in sorted(skipped))
    lines = [
        # /tmp holds 16 MB in a sandbox. The workspace is the larger of the two.
        "export TMPDIR=/workspace/tmp",
        'mkdir "$TMPDIR"',
        f"cd {shlex.quote(str(SANDBOX_ROOT / directory))}",
        "status=0",
    ]
    lines += [
        f"{shlex.quote(str(test))} {'--exact ' + skips if skips else ''} || status=1"
        for test in sorted(tests)
    ]
    return "\n".join([*lines, "exit $status", ""])


def stage(root: Path, directory: str, found: Programs, destination: Path) -> None:
    """Copy the tracked package files and its programs to the paths compiled into the tests."""
    tracked = git(root, "ls-files", "-z", "--", directory).split("\0")[:-1]
    sources = [root / name for name in tracked]
    names = tracked + [str(p.relative_to(SANDBOX_ROOT)) for p in found.commands + found.tests]
    for source, name in zip(sources + found.commands + found.tests, names, strict=True):
        # Boxie accepts regular files only, and a deleted file can still be tracked.
        if source.is_file() and not source.is_symlink():
            target = destination / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)


def every_program_passed(output: str, programs: int) -> bool:
    """Require each program's own summary, because the shell that reports the status is ours too."""
    passed = re.findall(r"test result: ok\. (\d+) passed", output)
    return len(passed) == programs and any(int(count) for count in passed)


def run_job(root: Path, script_file: Path, inputs: Path) -> subprocess.CompletedProcess[str]:
    command = [
        *("uv", "run", "--quiet", "--locked", "--no-dev", "--project", str(root)),
        *("--package", "local-dev", "--", "local-dev", "boxie", "run"),
        *(str(script_file), "--directory", str(inputs)),
    ]
    return subprocess.run(
        command, cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False
    )


def check(root: Path, packages: list[Package], names: list[str]) -> list[str]:
    """Return the packages whose tests failed or whose job has no result."""
    directories = {p.name: p.directory.relative_to(root).as_posix() for p in packages}
    skips = parse_skips(SKIPS.read_text())
    # Path selectors name the checkout, which Cargo sees at the sandbox's path here.
    selectors = {
        name: selector.replace(root.as_uri(), SANDBOX_ROOT.as_uri())
        for name, selector in cargo_selectors(root, packages).items()
    }
    built = build(root, names, selectors)

    def run(name: str) -> bool:
        started = time.monotonic()
        with tempfile.TemporaryDirectory(prefix="boxie-check-") as temporary:
            inputs, job = Path(temporary) / "inputs", Path(temporary) / f"{name}.sh"
            stage(root, directories[name], built[name], inputs)
            job.write_text(script(directories[name], built[name].tests, skips.get(name, [])))
            result = run_job(root, job, inputs)
        elapsed = time.monotonic() - started
        passed = result.returncode == 0 and every_program_passed(
            result.stdout, len(built[name].tests)
        )
        if passed:
            verdict = "passed"
        elif result.returncode:
            verdict = f"failed ({result.returncode})"
        else:
            verdict = "failed (a test program reported no result)"
        note = f", {len(skips[name])} skipped" if name in skips else ""
        print(f"{name}: {verdict} in {elapsed:.0f} s{note}", file=sys.stderr, flush=True)
        if not passed:
            print(result.stdout, file=sys.stderr, flush=True)
        return passed

    with ThreadPoolExecutor(PARALLEL) as pool:
        return [
            name for name, passed in zip(names, pool.map(run, names), strict=True) if not passed
        ]
