"""The default shell seeds disposable files and resolves uploaded commands.

Bash stands in for Shish here. The sandbox smoke workflow checks the shipped image.
"""

import os
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
BUILTINS = ("echo", "false", "printf", "pwd", "test", "true")


@pytest.mark.parametrize("uploaded_builtins", [False, True])
def test_default_shell_supports_files_and_uploaded_builtins(
    tmp_path: Path, uploaded_builtins: bool
) -> None:
    workspace = tmp_path / "workspace"
    artifact = tmp_path / "artifact"
    workspace.mkdir()
    artifact.mkdir()
    if uploaded_builtins:
        for name in BUILTINS:
            executable = artifact / name
            executable.write_text(f"#!/bin/sh\nprintf 'uploaded-{name}\\n'\n")
            executable.chmod(0o755)
    shims = tmp_path / "shims"
    shims.mkdir()
    shish = shims / "shish"
    shish.write_text('#!/bin/bash\nexec /bin/bash --noprofile --rcfile "$4" -i\n')
    shish.chmod(0o755)
    script = (ROOT / "packages/boxie/sandbox/shell.sh").read_text()
    script = script.replace("/opt/boxie", str(ROOT / "packages/boxie/sandbox"))
    script = script.replace("/tmp/shishrc", str(tmp_path / "shishrc"))
    script = script.replace("/opt/fixtures", str(ROOT / "packages/boxie/sandbox/fixtures"))
    script = script.replace("/workspace", str(workspace)).replace("/opt/artifact", str(artifact))
    result = subprocess.run(
        ["bash", "-c", script],
        input="".join(f"type -t {name}; command -v {name}\n" for name in BUILTINS)
        + "true; false; /usr/bin/printf 'status:%s\\n' \"$?\"; exit 0\n",
        cwd=workspace,
        env={**os.environ, "PATH": f"{shims}:{os.environ['PATH']}", "TERM": "xterm-256color"},
        text=True,
        capture_output=True,
        timeout=10,
    )
    assert result.returncode == 0, result.stderr
    expected = [
        line
        for name in BUILTINS
        for line in (("file", str(artifact / name)) if uploaded_builtins else ("builtin", name))
    ]
    expected.extend(
        ["uploaded-true", "uploaded-false", "status:0"] if uploaded_builtins else ["status:1"]
    )
    assert result.stdout.splitlines() == expected
    for source in (ROOT / "packages/boxie/sandbox/fixtures").rglob("*"):
        if source.is_file():
            relative = source.relative_to(ROOT / "packages/boxie/sandbox/fixtures")
            assert (workspace / relative).read_bytes() == source.read_bytes()
