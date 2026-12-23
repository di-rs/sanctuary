"""Selection, staging and job scripts for running package tests in Boxie."""

import json
import re
import subprocess
from pathlib import Path

import pytest
from cli_check import boxie
from cli_check.boxie import (
    SKIPS,
    Programs,
    every_program_passed,
    parse_skips,
    programs,
    script,
    stage,
)
from cli_check.workspace import Binary, Package


def test_every_skip_names_exactly_one_test() -> None:
    """A skip applies to all of a package's test programs, so its name must be unique there."""
    root = Path(__file__).resolve().parents[3]
    for package, tests in parse_skips(SKIPS.read_text()).items():
        directory = next(
            d / package for d in (root / "buildins", root / "packages") if (d / package).is_dir()
        )
        sources = [*directory.rglob("*.rs"), directory / "tests/cases.toml"]
        text = "\n".join(path.read_text() for path in sources if path.exists())
        for test in set(tests) - {"catalog_is_valid"}:
            definition = rf'\bfn {test}\(|^name = "{test}"$'
            if test == "readme_example":
                definition += "|readme_example!"
            found = re.findall(definition, text, re.MULTILINE)
            assert len(found) == 1, f"{package}::{test}"


@pytest.mark.parametrize("entries", ['"find"', '"find::a", "find::a"'])
def test_malformed_skips_are_refused(entries: str) -> None:
    with pytest.raises(ValueError, match="PACKAGE::TEST"):
        parse_skips(f'[[skip]]\nreason = "links"\ntests = [{entries}]\n')


@pytest.mark.parametrize(
    ("output", "ran"),
    [
        ("test result: ok. 0 passed; 0 failed\ntest result: ok. 3 passed; 0 failed\n", True),
        ("test result: ok. 3 passed; 0 failed\n", False),
        ("test result: ok. 0 passed; 0 failed\ntest result: ok. 0 passed; 0 failed\n", False),
        ("test result: ok. 3 passed; 0 failed\ntest result: FAILED. 1 passed; 1 failed\n", False),
    ],
)
def test_a_pass_needs_every_programs_summary(output: str, *, ran: bool) -> None:
    assert every_program_passed(output, 2) is ran


def test_another_checkout_at_the_sandbox_path_is_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    link = tmp_path / "link"
    link.symlink_to(tmp_path)
    for path, root in ((tmp_path, tmp_path.parent), (link, tmp_path)):
        monkeypatch.setattr(boxie, "SANDBOX_ROOT", path)
        with pytest.raises(ValueError, match="mount --bind"):
            boxie.build(root, [], {})


def test_cargo_messages_separate_commands_from_test_programs(tmp_path: Path) -> None:
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text('[package]\nname = "one"\n')

    def artifact(executable: str | None, kind: str, *, test: bool) -> str:
        return json.dumps(
            {
                "reason": "compiler-artifact",
                "manifest_path": str(manifest),
                "executable": executable,
                "target": {"kind": [kind]},
                "profile": {"test": test},
            }
        )

    lines = [
        artifact("/t/one", "bin", test=False),
        artifact("/t/cli-1", "test", test=True),
        artifact(None, "lib", test=False),
        json.dumps({"reason": "build-finished"}),
    ]
    assert programs("\n".join(lines), ["one"]) == {
        "one": Programs([Path("/t/one")], [Path("/t/cli-1")])
    }
    with pytest.raises(ValueError, match="no tests for one"):
        programs(lines[0], ["one"])


@pytest.mark.parametrize(("failing", "expected"), [((), 0), (("first",), 1), (("second",), 1)])
def test_a_job_runs_every_test_program_and_reports_any_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, failing: tuple[str, ...], expected: int
) -> None:
    monkeypatch.setattr(boxie, "SANDBOX_ROOT", tmp_path)
    log = tmp_path / "log"
    for name in ("first", "second"):
        program = tmp_path / name
        program.write_text(f'#!/bin/sh\necho "{name} $*" >>"{log}"\nexit {int(name in failing)}\n')
        program.chmod(0o755)
    text = script(".", [tmp_path / "first", tmp_path / "second"], ["slow test"])
    text = text.replace("/workspace/tmp", str(tmp_path / "tmp"))
    assert subprocess.run(["bash", "-c", text], check=False).returncode == expected
    assert log.read_text() == "first --exact --skip slow test\nsecond --exact --skip slow test\n"


def test_staging_keeps_compiled_paths_and_leaves_out_links(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, sandbox, destination = tmp_path / "root", tmp_path / "sandbox", tmp_path / "out"
    (root / "one/tests").mkdir(parents=True)
    (root / "one/tests/input").write_text("data")
    (root / "one/tests/link").symlink_to("input")
    program = sandbox / "target/debug/one"
    program.parent.mkdir(parents=True)
    program.write_bytes(b"ELF")
    monkeypatch.setattr(boxie, "SANDBOX_ROOT", sandbox)
    monkeypatch.setattr(boxie, "git", lambda *_: "one/tests/input\0one/tests/link\0one/gone\0")
    stage(root, "one", Programs([program], []), destination)
    files = {p.relative_to(destination).as_posix() for p in destination.rglob("*") if p.is_file()}
    assert files == {"one/tests/input", "target/debug/one"}


def test_a_test_only_change_selects_its_command(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def package(name: str) -> Package:
        directory = tmp_path / name
        binary = Binary(name=directory.name, source=directory / "src/main.rs")
        return Package(
            name=directory.name,
            description="",
            directory=directory,
            manifest={},
            binaries=(binary,),
            library=False,
        )

    paths = ["buildins/one/tests/cli.rs", "tools/check/tests/cli.rs", "buildins/two/README.md"]
    monkeypatch.setattr(boxie, "changed_paths", lambda *_: paths)
    monkeypatch.setattr(boxie, "binary_changes", lambda *_: ["three"])
    packages = [package("buildins/one"), package("buildins/two"), package("tools/check")]
    assert boxie.affected(tmp_path, packages, "base", "head") == ["one", "three"]


def test_a_changed_skip_selects_its_command(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def show(_: Path, *args: str) -> str:
        entries = '"one::a"' if args[-1].startswith("base:") else '"one::a", "two::b"'
        content = f'[[skip]]\nreason = "links"\ntests = [{entries}]\n'
        return {"merge-base": "base\n", "ls-tree": "found\n", "show": content}[args[0]]

    monkeypatch.setattr(boxie, "git", show)
    monkeypatch.setattr(
        boxie, "changed_paths", lambda *_: ["tools/cli-check/src/cli_check/boxie-skips.toml"]
    )
    monkeypatch.setattr(boxie, "binary_changes", lambda *_: [])
    packages = [
        Package(
            name=name,
            description="",
            directory=tmp_path / "buildins" / name,
            manifest={},
            binaries=(Binary(name=name, source=tmp_path / name),),
            library=False,
        )
        for name in ("one", "two")
    ]
    assert boxie.affected(tmp_path, packages, "base", "head") == ["two"]
