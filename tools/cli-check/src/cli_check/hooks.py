"""Run commit checks for packages selected by the filenames supplied by Git hooks."""

import argparse
import os
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

from cli_check.affected import lock_closures, production_change
from cli_check.workspace import (
    Package,
    cargo_selectors,
    discover,
    find_root,
    load_toml,
    strings,
    table,
    tables,
)

RUST_CONFIG = {
    "Cargo.toml",
    "prek.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "clippy.toml",
    ".clippy.toml",
    ".cargo/config.toml",
    ".config/nextest.toml",
}
PYTHON_CONFIG = {"pyproject.toml", "uv.lock", ".python-version", "ruff.toml", ".ruff.toml"}
UV = ["uv", "run", "--locked"]


def owner(path: str, directories: set[str]) -> str | None:
    matches = [directory for directory in directories if Path(path).is_relative_to(directory)]
    return max(matches, key=len, default=None)


def consumers(changed: set[str], dependencies: dict[str, set[str]]) -> set[str]:
    selected = set(changed)
    while added := {name for name, deps in dependencies.items() if deps & selected} - selected:
        selected.update(added)
    return selected


def rust_packages(root: Path, paths: list[str], *, dependents: bool) -> list[Package]:
    packages = sorted(discover(root), key=lambda package: package.name)
    directories = {p.directory.relative_to(root).as_posix(): p.name for p in packages}
    if RUST_CONFIG.intersection(paths):
        return packages
    selected = {
        directories[directory]
        for path in paths
        if (directory := owner(path, set(directories))) is not None
    }
    changed = {
        name
        for directory, name in directories.items()
        if any(production_change(path, directory) for path in paths)
    }
    if dependents and changed:
        closures = lock_closures((root / "Cargo.lock").read_text())
        for name in directories.values():
            if name not in closures:
                raise ValueError(f"Package missing from Cargo.lock: {name}")
            if any(not source and dep in changed for dep, _, source in closures[name]):
                selected.add(name)
    return [package for package in packages if package.name in selected]


def python_workspace(root: Path) -> tuple[list[str], list[dict[str, object]]]:
    config = table(table(load_toml(root / "pyproject.toml")["tool"])["pytest"])
    testpaths = strings(config["testpaths"], "tool.pytest.testpaths")
    return testpaths, tables(load_toml(root / "uv.lock")["package"])


def local_python_sources(
    records: list[dict[str, object]],
) -> Iterator[tuple[dict[str, object], str]]:
    for record in records:
        source = table(record["source"])
        directory = source.get("editable", source.get("virtual"))
        if isinstance(directory, str) and directory != ".":
            yield record, directory


def python_packages(root: Path, paths: list[str], *, dependents: bool) -> list[str]:
    testpaths, records = python_workspace(root)
    directories = {Path(path).parent.as_posix() for path in testpaths}
    local: dict[str, str] = {}
    for record, source in local_python_sources(records):
        local[str(record["name"])] = source
        if owner(source, directories) is None:
            directories.add(source)
    if PYTHON_CONFIG.intersection(paths):
        return sorted(directories)
    file_owners = {
        path: directory for path in paths if (directory := owner(path, directories)) is not None
    }
    selected = set(file_owners.values())
    if "tools/github_transport.py" in paths:
        selected.update({"tools/cli-bench", "tools/cli-playground"} & directories)
    if not dependents or not selected:
        return sorted(selected)
    package_owners: dict[object, str | None] = {
        name: owner(path, directories) for name, path in local.items()
    }
    dependencies: dict[str, set[str]] = {directory: set() for directory in directories}
    for record in records:
        package_scope = package_owners.get(record["name"])
        if package_scope is None:
            continue
        for dep in tables(record.get("dependencies", [])):
            target = package_owners.get(dep["name"])
            if target is not None and target != package_scope:
                dependencies[package_scope].add(target)
    # These tooling, test and composition imports are outside runtime metadata.
    extra = {
        "tools/cli-bench": {"tools/cli-check"},
        "tools/cli-playground": {"packages/boxie", "tools/cli-check"},
        "infra": {"packages/boxie", "tools/cli-playground"},
    }
    for directory, deps in extra.items():
        if directory in dependencies:
            dependencies[directory].update(deps & directories)
    if "packages/boxie/tests/support/boxie_test_support/dependencies.py" in paths:
        return sorted(directories)
    changed = {
        directory
        for path, directory in file_owners.items()
        if (
            not Path(path).is_relative_to(f"{directory}/tests")
            or path.startswith("packages/boxie/tests/support/")
        )
    }
    return sorted(selected | consumers(changed, dependencies))


def commands(root: Path, hook: str, paths: list[str]) -> list[list[str]]:
    if hook in {"ruff", "ruff-format"}:
        scopes = {
            Path(path).parent.as_posix()
            for path in paths
            if Path(path).name in {"pyproject.toml", "ruff.toml", ".ruff.toml"}
        }
        if (PYTHON_CONFIG | {"prek.toml"}).intersection(paths):
            scopes = {"."}
        targets = scopes | {
            path
            for path in paths
            if Path(path).suffix in {".py", ".pyi"} and (root / path).is_file()
        }
        targets = {
            path
            for path in targets
            if not any(path != scope and Path(path).is_relative_to(scope) for scope in scopes)
        }
        args = ["check"] if hook == "ruff" else ["format", "--check"]
        return [[*UV, "ruff", *args, "--force-exclude", "--", *sorted(targets)]] if targets else []
    if hook.startswith("cargo-") or hook == "cli-check":
        if hook == "cli-check" and any(Path(path).name == "README.md" for path in paths):
            return [[*UV, "cli-check"]]
        if hook == "cli-check" and any(
            path in {"README.md", "pyproject.toml", "uv.lock", "prek.toml"}
            or path.startswith("tools/cli-check/")
            for path in paths
        ):
            paths = [*paths, "Cargo.toml"]
        packages = rust_packages(root, paths, dependents=hook in {"cargo-clippy", "cargo-nexttest"})
        if not packages:
            return []
        names = [package.name for package in packages]
        if hook in {"cargo-clippy", "cargo-nexttest"}:
            names = list(cargo_selectors(root, packages).values())
        args = [arg for name in names for arg in ("-p", name)]
        if hook == "cargo-fmt":
            return [["cargo", "fmt", *args, "--", "--check"]]
        if hook == "cargo-clippy":
            return [
                [
                    "cargo",
                    "clippy",
                    "--locked",
                    *args,
                    "--all-targets",
                    "--all-features",
                    "--",
                    "-D",
                    "warnings",
                    "-F",
                    "unsafe_code",
                ]
            ]
        if hook == "cargo-nexttest":
            return [
                [
                    "cargo",
                    "nextest",
                    "run",
                    "--locked",
                    *args,
                    "--hide-progress-bar",
                    "--failure-output",
                    "final",
                ]
            ]
        return [[*UV, "cli-check", *args]]
    directories = python_packages(root, paths, dependents=hook in {"mypy", "python-tests"})
    if not directories:
        return []
    if hook == "python-tests":
        tests = [
            f"{directory}/tests"
            for directory in directories
            if (root / directory / "tests").is_dir()
        ]
        return [[*UV, "pytest", *tests]] if tests else []
    if hook == "mypy":
        return [[*UV, "mypy", *directories]]
    raise ValueError(f"Unknown package hook: {hook}")


def mypy_environment(root: Path) -> dict[str, str]:
    testpaths, records = python_workspace(root)
    paths = [root / path for path in testpaths]
    for _, directory in local_python_sources(records):
        package = root / directory
        paths.append(package / "src" if (package / "src").is_dir() else package)
    # Resolve local imports without treating installed, unmarked packages as Any.
    search = [*map(str, paths), *filter(None, os.environ.get("MYPYPATH", "").split(os.pathsep))]
    return dict(os.environ, MYPYPATH=os.pathsep.join(dict.fromkeys(search)))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "hook",
        choices=(
            "cargo-fmt",
            "cargo-clippy",
            "cargo-nexttest",
            "cli-check",
            "ruff",
            "ruff-format",
            "mypy",
            "python-tests",
        ),
    )
    parser.add_argument("paths", nargs="+")
    args = parser.parse_args()
    try:
        root = find_root(Path.cwd())
        for command in commands(root, args.hook, args.paths):
            print(" ".join(command), flush=True)
            environment = mypy_environment(root) if args.hook == "mypy" else None
            result = subprocess.run(command, cwd=root, env=environment, check=False)
            if result.returncode:
                return result.returncode
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Cannot run package hook: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
