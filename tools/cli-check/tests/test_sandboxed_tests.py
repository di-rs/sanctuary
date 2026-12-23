"""Selection, staging and job scripts for running package tests in Boxie."""

import json
import subprocess
from pathlib import Path

import pytest
from cli_check import boxie
from cli_check.boxie import Programs, load_skips, programs, script, stage
from cli_check.workspace import Binary, Package


def test_every_skip_names_a_test_that_exists() -> None:
    root = Path(__file__).resolve().parents[3]
    for package, tests in load_skips().items():
        directory = next(
            d for d in (root / "buildins", root / "packages") if (d / package).is_dir()
        )
        sources = [
            p for p in (directory / package / "tests").rglob("*") if p.suffix in {".rs", ".toml"}
        ]
        text = "\n".join(p.read_text() for p in sources)
        for test in tests:
            generated = {"readme_example", "catalog_is_valid"}
            assert test in generated or test in text, f"{package}::{test}"


@pytest.mark.parametrize("entries", ['"find"', '"find::a", "find::a"'])
def test_malformed_skips_are_refused(tmp_path: Path, entries: str) -> None:
    path = tmp_path / "skips.toml"
    path.write_text(f'[[skip]]\nreason = "links"\ntests = [{entries}]\n')
    with pytest.raises(ValueError, match="PACKAGE::TEST"):
        load_skips(path)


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
