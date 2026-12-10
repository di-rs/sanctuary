import shutil
import subprocess
from pathlib import Path

import pytest

VERIFIER = Path(__file__).resolve().parents[1] / "verify-gnu.sh"


@pytest.mark.parametrize("alias", ["symlink", "copy"])
def test_verifier_rejects_candidate_identical_to_reference(tmp_path: Path, alias: str) -> None:
    program = Path("/usr/bin/true")
    if not program.is_file():
        pytest.skip("requires a system true executable")
    candidate = tmp_path / "true"
    if alias == "symlink":
        candidate.symlink_to(program)
    else:
        shutil.copyfile(program, candidate)
    result = subprocess.run(
        ["bash", str(VERIFIER), str(tmp_path)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 1
    assert "Candidate and reference share an executable: true" in result.stderr
