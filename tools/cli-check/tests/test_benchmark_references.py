import sys
from pathlib import Path

import pytest
from cli_check.benchmark import load_suite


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
