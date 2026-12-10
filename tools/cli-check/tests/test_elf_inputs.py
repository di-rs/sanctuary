"""ELF catalog fixtures are staged independently for each package."""

import hashlib
from pathlib import Path


def test_packaged_elf_samples_match() -> None:
    buildins = Path(__file__).resolve().parents[3] / "buildins"

    def digest(package: str) -> str:
        return hashlib.sha256(
            (buildins / package / "tests/inputs/sample.elf").read_bytes()
        ).hexdigest()

    canonical = digest("nm")
    for package in ("objcopy", "objdump", "readelf", "size"):
        assert digest(package) == canonical, f"{package} has a different sample.elf"
