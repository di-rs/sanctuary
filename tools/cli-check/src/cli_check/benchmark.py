"""Parse benchmark suites consistently without executing their commands."""

import os
import re
import sys
import tomllib
from pathlib import Path
from typing import NotRequired, TypedDict, TypeGuard, cast

NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*\Z")


class Case(TypedDict):
    name: str
    args: list[str]
    reference: NotRequired[str | None]
    reference_args: NotRequired[list[str]]
    append_fixture_pid: NotRequired[bool]
    stdin: NotRequired[str]
    stdout_prefix_bytes: NotRequired[int]
    prepare: NotRequired[str]
    check: NotRequired[str]
    expected_exit: NotRequired[int]


class Suite(TypedDict):
    binary: str
    platforms: NotRequired[list[str]]
    cases: list[Case]
    reference: NotRequired[str]
    generate: NotRequired[list[list[str]]]
    env: NotRequired[dict[str, str]]


def require(condition: object, message: str) -> None:
    if not condition:
        raise ValueError(message)


def string(value: object) -> TypeGuard[str]:
    return isinstance(value, str) and "\0" not in value


def argv(value: object) -> TypeGuard[list[str]]:
    return isinstance(value, list) and all(string(item) for item in value)


def fields(table: object, allowed: set[str], location: str) -> dict[str, object]:
    require(isinstance(table, dict), f"{location} must be a table")
    table = cast(dict[str, object], table)
    require(
        not (table.keys() - allowed), f"unknown {location} fields: {sorted(table.keys() - allowed)}"
    )
    return table


def resolve_reference(value: object) -> str | None:
    """Resolve the host reference, preserving explicit platform choices."""
    if isinstance(value, dict):
        platforms = fields(value, {"darwin", "linux"}, "reference platform")
        require(
            platforms and all(string(path) and path for path in platforms.values()),
            "platform references must be nonempty executable paths or names",
        )
        return cast(str | None, platforms.get(sys.platform))
    if not string(value) or not value:
        raise ValueError("reference must be a nonempty executable path or name")
    for directory in os.environ.get("BENCHMARK_REFERENCE_DIRS", "").split(os.pathsep):
        if directory:
            candidate = Path(directory) / Path(value).name
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)
    return value


def load_suite(path: Path) -> Suite:
    with path.open("rb") as source:
        suite: dict[str, object] = tomllib.load(source)
    fields(suite, {"binary", "platforms", "reference", "generate", "env", "cases"}, "suite")
    if "platforms" in suite:
        platforms = suite["platforms"]
        require(
            argv(platforms)
            and platforms
            and all(name in {"darwin", "linux"} for name in platforms)
            and len(platforms) == len(set(platforms)),
            "platforms must list distinct supported systems: darwin or linux",
        )
    binary = suite.get("binary")
    require(string(binary) and NAME.fullmatch(binary), "binary must be a plain executable name")
    if "reference" in suite:
        reference = resolve_reference(suite["reference"])
        if reference is None:
            del suite["reference"]
        else:
            suite["reference"] = reference
    recipes = suite.get("generate", [])
    require(
        isinstance(recipes, list) and all(argv(recipe) and recipe for recipe in recipes),
        "generate must contain Biggie argument arrays",
    )
    env = suite.get("env", {})
    require(
        isinstance(env, dict)
        and all(
            re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", key) and string(value)
            for key, value in env.items()
        ),
        "env must contain environment names and string values",
    )
    cases = suite.get("cases")
    require(isinstance(cases, list) and cases, "suite requires at least one case")
    names: set[str] = set()
    for raw_case in cast(list[object], cases):
        case = fields(
            raw_case,
            {
                "name",
                "args",
                "reference",
                "reference_args",
                "append_fixture_pid",
                "stdin",
                "stdout_prefix_bytes",
                "prepare",
                "check",
                "expected_exit",
            },
            "case",
        )
        name = case.get("name")
        require(
            string(name) and NAME.fullmatch(name), "case name must be a filename-safe identifier"
        )
        name = cast(str, name)
        require(name.casefold() != "metadata", "metadata is a reserved case name")
        require(name.casefold() not in names, f"duplicate case name: {name}")
        names.add(name.casefold())
        require(argv(case.get("args")), f"{name}: args must be an array of strings")
        if "reference" in case:
            case["reference"] = resolve_reference(case["reference"])
        require(
            isinstance(case.get("append_fixture_pid", False), bool),
            f"{name}: append_fixture_pid must be a boolean",
        )
        if "reference_args" in case:
            require(
                argv(case["reference_args"]), f"{name}: reference_args must be an array of strings"
            )
        for hook in ("prepare", "check"):
            if hook in case:
                require(string(case[hook]), f"{name}: {hook} must be a shell string")
        if "stdin" in case:
            value = case["stdin"]
            require(
                string(value)
                and value
                and not Path(value).is_absolute()
                and ".." not in Path(value).parts,
                f"{name}: stdin must be a relative filename within the working directory",
            )
        if "stdout_prefix_bytes" in case:
            limit = case["stdout_prefix_bytes"]
            require(
                type(limit) is int and limit > 0, f"{name}: stdout_prefix_bytes must be positive"
            )
            require(
                case.get("expected_exit", 0) == 0,
                f"{name}: stdout_prefix_bytes requires a successful pipeline",
            )
        expected = case.get("expected_exit", 0)
        require(
            type(expected) is int and 0 <= expected <= 255,
            f"{name}: expected_exit must be an integer from 0 to 255",
        )
    return cast(Suite, suite)
