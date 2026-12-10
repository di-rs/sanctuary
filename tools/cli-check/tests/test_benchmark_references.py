import os
import sys
from pathlib import Path

import pytest
from cli_check.benchmark import load_suite, resolve_reference


@pytest.mark.parametrize(("platform", "expected"), [("darwin", None), ("linux", "/usr/bin/namei")])
def test_reference_uses_only_the_declared_host(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, platform: str, expected: str | None
) -> None:
    path = tmp_path / "suite.toml"
    path.write_text(
        'binary = "namei"\nreference = { linux = "/usr/bin/namei" }\n[[cases]]\nname = "root"\nargs = ["/"]\n'
    )
    monkeypatch.setattr(sys, "platform", platform)
    assert load_suite(path).get("reference") == expected


@pytest.mark.parametrize("table", ["{}", '{ other = "cal" }', '{ linux = "" }'])
def test_reference_rejects_malformed_platform_tables(tmp_path: Path, table: str) -> None:
    path = tmp_path / "suite.toml"
    path.write_text(f'binary = "cal"\nreference = {table}\n[[cases]]\nname = "year"\nargs = []\n')
    with pytest.raises(ValueError, match="reference"):
        load_suite(path)


def test_provider_search_skips_nonexecutables_and_preserves_platform_paths(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    first, second = tmp_path / "first", tmp_path / "second"
    for directory in (first, second):
        directory.mkdir()
        (directory / "base64").touch()
    (second / "base64").chmod(0o755)
    monkeypatch.setenv("BENCHMARK_REFERENCE_DIRS", os.pathsep.join(map(str, (first, second))))
    monkeypatch.setattr(sys, "platform", "darwin")
    assert resolve_reference("/usr/bin/base64") == str(second / "base64")
    assert resolve_reference({"darwin": "/usr/bin/base64"}) == "/usr/bin/base64"
    assert resolve_reference({"linux": "base64"}) is None


@pytest.mark.parametrize("value", ["[]", '["windows"]', '"linux"', '["linux", "linux"]'])
def test_invalid_suite_platforms_are_rejected(tmp_path: Path, value: str) -> None:
    path = tmp_path / "suite.toml"
    path.write_text(f'binary = "free"\nplatforms = {value}\n[[cases]]\nname = "mem"\nargs = []\n')
    with pytest.raises(ValueError, match="platforms"):
        load_suite(path)
