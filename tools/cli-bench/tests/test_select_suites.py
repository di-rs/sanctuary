"""Selection regressions against real, temporary Git workspaces."""

from pathlib import Path

import pytest
from conftest import Repository
from select_suites import Suite


def test_suite_record_rejects_empty_path() -> None:
    with pytest.raises(ValueError):
        Suite(path="", package="tail", directory="buildins/tail", generate=False)


def test_whole_pr_uses_merge_base_and_includes_earlier_commits(repo: Repository) -> None:
    repo.git("checkout", "-b", "feature")
    repo.write("buildins/tail/src/main.rs", "// changed\n")
    repo.commit()
    repo.write("README.md", "documentation in final PR commit\n")
    repo.commit()
    repo.git("checkout", "main")
    repo.write("buildins/echo/src/main.rs", "// target branch only\n")
    repo.base = repo.commit()
    repo.git("checkout", "feature")

    result = repo.selection()
    assert result["suites"] == ["buildins/tail/benches/cli-bench.toml"]
    assert result["packages"] == ["biggie", "tail"]
    assert result["binaries"] == ["tail"]
    assert (result["runs"], result["warmup"]) == (1, 0)
    summary = (repo.root / "summary.md").read_text()
    assert "tail" in summary and "1" in summary


def test_runner_matrix_respects_explicit_platforms(repo: Repository) -> None:
    path = repo.root / "buildins/tail/benches/cli-bench.toml"
    path.write_text('platforms = ["linux"]\n' + path.read_text())
    repo.write("buildins/echo/src/main.rs", "// changed echo\n")
    repo.write("buildins/tail/src/main.rs", "// changed tail\n")
    repo.commit()
    linux, macos = repo.selection()["runners"]
    assert linux["os"] == "ubuntu-24.04"
    assert linux["packages"] == ["biggie", "echo", "tail"]
    assert linux["binaries"] == ["echo", "tail"]
    assert macos == {
        "os": "macos-15",
        "binaries": ["echo"],
        "packages": ["echo"],
        "suites": ["buildins/echo/benches/cli-bench.toml"],
    }


def test_empty_selection_has_no_runners(repo: Repository) -> None:
    assert repo.selection()["runners"] == []


def test_deleted_source_still_selects_owner(repo: Repository) -> None:
    repo.write("buildins/echo/src/module.rs", "// module\n")
    repo.base = repo.commit()
    (repo.root / "buildins/echo/src/module.rs").unlink()
    repo.commit()
    assert repo.selection()["packages"] == ["echo"]


@pytest.mark.parametrize(
    ("path", "content"),
    [
        ("buildins/echo/src/nested/module.rs", "pub fn run() {}\n"),
        ("buildins/echo/build.rs", "fn main() {}\n"),
    ],
)
def test_nested_source_and_build_script_select_owner(
    repo: Repository, path: str, content: str
) -> None:
    repo.write(path, content)
    repo.commit()
    assert repo.selection()["packages"] == ["echo"]


def test_suite_change_does_not_select_any_cli(repo: Repository) -> None:
    repo.write(
        "buildins/echo/benches/other.toml",
        'binary = "echo"\n[[cases]]\nname = "sample"\nargs = []\n',
    )
    repo.base = repo.commit()
    repo.write_suite("buildins/echo", "echo", generate=True)
    repo.commit()
    result = repo.selection()
    assert result["suites"] == []
    assert result["packages"] == []


def test_deleted_suite_is_not_scheduled(repo: Repository) -> None:
    (repo.root / "buildins/tail/benches/cli-bench.toml").unlink()
    repo.commit()
    assert repo.selection()["suites"] == []


@pytest.mark.parametrize(
    "path",
    [
        "README.md",
        "buildins/tail/src/README.md",
        "buildins/tail/src/input.txt",
        "buildins/tail/examples/demo.rs",
        "buildins/tail/README.md",
        "buildins/tail/tests/cli.rs",
        "utils/cli-log/tests/basic.rs",
        "packages/biggie/benches/performance.rs",
        "tools/cli-bench/tests/test_bench.py",
        "tools/cli-bench/tests/test_select_suites.py",
        "tools/cli-bench/tests/conftest.py",
        "uv.lock",
        "pyproject.toml",
        "ruff.toml",
        "mypy.ini",
    ],
)
def test_docs_tests_and_python_tool_configuration_skip_native_suites(
    repo: Repository, path: str
) -> None:
    repo.write(path, "test or documentation change\n")
    repo.commit()
    result = repo.selection()
    assert result["suites"] == []
    assert result["packages"] == []


@pytest.mark.parametrize(
    "path",
    [
        "Cargo.toml",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "tools/cli-bench/bench.py",
        "tools/cli-bench/select_suites.py",
        "tools/cli-check/src/cli_check/workspace.py",
        ".github/workflows/cli-bench.yml",
        ".python-version",
    ],
)
def test_global_build_and_runner_changes_never_select_suites(repo: Repository, path: str) -> None:
    target = repo.root / path
    previous = target.read_text() if target.exists() else ""
    if path == "rust-toolchain.toml":
        previous = (Path(__file__).resolve().parents[3] / path).read_text()
    repo.write(path, previous + "\n# changed\n")
    repo.commit()
    assert repo.selection()["suites"] == []


@pytest.mark.parametrize(
    ("path", "content"),
    [
        ("packages/biggie/src/main.rs", "// changed\n"),
        ("packages/biggie/build.rs", "fn main() {}\n"),
    ],
)
def test_biggie_code_changes_select_only_biggie(repo: Repository, path: str, content: str) -> None:
    repo.write(path, content)
    repo.commit()
    result = repo.selection()
    assert result["suites"] == ["packages/biggie/benches/cli-bench.toml"]
    assert result["packages"] == ["biggie"]


@pytest.mark.parametrize(
    ("path", "content"),
    [
        ("utils/cli-log/src/lib.rs", "// shared logger\n"),
        ("utils/cli-log/build.rs", "fn main() {}\n"),
        ("utils/cli-log/Cargo.toml", '[package]\nname = "cli-log"\nversion = "0.1.1"\n'),
        ("utils/shared/src/lib.rs", "// shared helper\n"),
        ("utils/shared/build.rs", "fn main() {}\n"),
        ("utils/shared/Cargo.toml", '[package]\nname = "shared"\nversion = "0.1.1"\n'),
    ],
)
def test_shared_library_changes_never_select_consumers(
    repo: Repository, path: str, content: str
) -> None:
    repo.write("utils/shared/Cargo.toml", '[package]\nname = "shared"\n')
    repo.write("utils/shared/src/lib.rs", "// original helper\n")
    repo.lock(
        {
            "echo": ["shared"],
            "tail": [],
            "wc": [],
            "biggie": [],
            "shared": ["cli-log"],
            "cli-log": [],
        }
    )
    repo.base = repo.commit()
    repo.write(path, content)
    repo.commit()
    assert repo.selection()["binaries"] == []


def test_lockfile_dependency_additions_never_select_consumers(
    repo: Repository,
) -> None:
    repo.lock({"echo": ["shared"], "tail": [], "wc": [], "biggie": [], "shared": []})
    repo.write(
        "Cargo.lock",
        (repo.root / "Cargo.lock")
        .read_text()
        .replace(
            'name = "shared"\nversion = "0.1.0"',
            'name = "shared"\nversion = "0.1.0"\nsource = "registry+https://example.invalid/index"',
        ),
    )
    repo.base = repo.commit()
    before = (repo.root / "Cargo.lock").read_text()
    repo.write(
        "Cargo.lock",
        before.replace('["shared"]', '["shared 0.1.0"]').replace(
            'name = "tail"\nversion = "0.1.0"\ndependencies = []',
            'name = "tail"\nversion = "0.1.0"\ndependencies = ["shared 0.2.0"]',
        )
        + '\n[[package]]\nname = "shared"\nversion = "0.2.0"\nsource = "registry+https://example.invalid/index"\n',
    )
    repo.commit()
    assert repo.selection()["binaries"] == []


def test_lockfile_transitive_updates_never_select_consumers(
    repo: Repository,
) -> None:
    repo.lock(
        {"echo": [], "tail": [], "wc": [], "biggie": ["helper"], "helper": ["leaf"], "leaf": []}
    )
    repo.base = repo.commit()
    repo.write(
        "Cargo.lock",
        (repo.root / "Cargo.lock")
        .read_text()
        .replace('name = "leaf"\nversion = "0.1.0"', 'name = "leaf"\nversion = "0.2.0"'),
    )
    repo.commit()
    assert repo.selection()["binaries"] == []


def test_lockfile_comments_do_not_select_any_cli(repo: Repository) -> None:
    repo.write("Cargo.lock", (repo.root / "Cargo.lock").read_text() + "\n# comment\n")
    repo.commit()
    assert repo.selection()["binaries"] == []


@pytest.mark.parametrize(
    "body",
    [
        None,
        "",
        "Benchmark-CLIs: auto",
        "Benchmark-CLIs: all",
        "Benchmark-CLIs: tail,wc",
        "Benchmark-CLIs: invalid",
        "Benchmark-CLIs: tail\nBenchmark-CLIs: wc",
    ],
)
def test_pr_body_cannot_override_code_only_selection(repo: Repository, body: str | None) -> None:
    assert repo.selection(body)["binaries"] == []
    repo.write("buildins/echo/src/main.rs", "// changed\n")
    repo.commit()
    result = repo.selection(body)
    assert result["binaries"] == ["echo"]
    assert (result["runs"], result["warmup"]) == (1, 0)


def test_cli_manifest_changes_do_not_select_benchmarks(repo: Repository) -> None:
    repo.write("buildins/echo/Cargo.toml", '[package]\nname = "echo"\nversion = "0.1.1"\n')
    repo.commit()
    assert repo.selection()["suites"] == []


def test_source_rename_selects_both_owners(repo: Repository) -> None:
    repo.write("buildins/echo/src/module.rs", "// module\n")
    repo.base = repo.commit()
    repo.git("mv", "buildins/echo/src/module.rs", "buildins/wc/src/moved.rs")
    repo.commit()
    assert repo.selection()["binaries"] == ["echo", "wc"]


def test_unrelated_source_does_not_match_a_cli_name_prefix(repo: Repository) -> None:
    repo.write("buildins/echo-extra/src/main.rs", "fn main() {}\n")
    repo.write("buildins/echo-extra/Cargo.toml", '[package]\nname = "echo-extra"\n')
    repo.commit()
    assert repo.selection()["suites"] == []


def test_library_only_package_is_not_a_cli_even_with_a_suite(repo: Repository) -> None:
    repo.write_suite("utils/cli-log", "cli-log")
    repo.write("utils/cli-log/src/lib.rs", "// changed\n")
    repo.commit()
    assert repo.selection()["suites"] == []


@pytest.mark.parametrize("body", ["New description", "Benchmark-CLIs: all"])
def test_body_edits_never_rerun_benchmarks(repo: Repository, body: str) -> None:
    repo.write("buildins/echo/src/main.rs", "// changed\n")
    repo.commit()
    assert repo.selection(body, previous_body="Before")["suites"] == []


def test_suite_binary_must_match_owning_package_even_when_unselected(repo: Repository) -> None:
    repo.write_suite("buildins/echo", "other-binary")
    repo.commit()
    result = repo.run_selector()
    assert result.returncode != 0
    assert result.stdout == ""
    assert "other-binary" in result.stderr
    assert "echo" in result.stderr


@pytest.mark.parametrize(
    "case",
    [
        'name = "metadata"\nargs = []',
        'name = "sample"\nargs = []\nunknown = true',
        'name = "sample"\nargs = "bad"',
        'name = "sample"\nargs = []\n[[cases]]\nname = "sample"\nargs = []',
    ],
)
def test_selector_rejects_invalid_suite_even_when_unselected(repo: Repository, case: str) -> None:
    repo.write("buildins/echo/benches/cli-bench.toml", 'binary = "echo"\n[[cases]]\n' + case + "\n")
    repo.commit()
    result = repo.run_selector()
    assert result.returncode == 1
    assert result.stdout == ""
    assert "select_suites:" in result.stderr
