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
