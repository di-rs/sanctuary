"""Reproducibility checks for normalized executable bundles."""

import hashlib
from pathlib import Path

from bundle_sizes import measure


def test_identical_directories_have_identical_manifests(tmp_path: Path) -> None:
    for folder in ("candidate", "reference"):
        directory = tmp_path / folder
        directory.mkdir()
        (directory / "cat").write_bytes(b"fixture")
    candidate = measure(tmp_path / "candidate", ["cat"])
    reference = measure(tmp_path / "reference", ["cat"])
    assert candidate == reference
    assert candidate["executables"]["cat"] == {
        "bytes": 7,
        "sha256": hashlib.sha256(b"fixture").hexdigest(),
    }
