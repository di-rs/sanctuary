import os
import runpy
import subprocess
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[1] / "verify-linux-references.py"


def test_compares_selected_linux_cases(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    catalog = tmp_path / "demo/tests/cases.toml"
    catalog.parent.mkdir(parents=True)
    catalog.write_text(
        "binary='demo'\nreference='gnu'\n"
        "[references.gnu]\nprogram='/bin/sh'\nplatform='linux'\n"
        "[references.bsd]\nprogram='/missing-bsd'\nplatform='macos'\n"
        "[[cases]]\nname='automatic'\n"
        "[[cases]]\nname='manual'\norigin.manual='specified by the package'\n"
        "[[cases]]\nname='native'\nexecution='rust'\n"
        "[[cases]]\nname='foreign'\norigin.reference='bsd'\n"
    )
    calls: list[list[str]] = []

    def capture(args: list[str | Path], *, check: bool) -> None:
        assert check
        calls.append([os.fspath(arg) for arg in args])

    monkeypatch.setattr(subprocess, "run", capture)
    main = runpy.run_path(os.fspath(SCRIPT))["main"]
    main(tmp_path, tmp_path)
    assert calls == [
        [
            str(tmp_path / "cli-testing"),
            "--suite",
            str(catalog),
            "compare",
            "--candidate",
            str(tmp_path / "demo"),
            "--case",
            "automatic",
        ]
    ]
    catalog.write_text(catalog.read_text().replace("/bin/sh", "/missing-linux-reference"))
    with pytest.raises(SystemExit, match="unavailable Linux reference gnu"):
        main(tmp_path, tmp_path)


@pytest.mark.parametrize("contents", ["missing", "empty", "no-linux"])
def test_empty_selection_fails(tmp_path: Path, contents: str) -> None:
    root = tmp_path / "packages"
    if contents != "missing":
        root.mkdir()
    if contents == "no-linux":
        catalog = root / "demo/tests/cases.toml"
        catalog.parent.mkdir(parents=True)
        catalog.write_text(
            "binary='demo'\nreference='foreign'\n"
            "[references.foreign]\nprogram='/bin/sh'\nplatform='macos'\n"
            "[[cases]]\nname='foreign_case'\n"
        )
    main = runpy.run_path(os.fspath(SCRIPT))["main"]
    with pytest.raises(SystemExit) as failure:
        main(tmp_path, root)
    assert str(root) in str(failure.value)
