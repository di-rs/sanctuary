from __future__ import annotations

import argparse
import json
import tarfile
import tempfile
from compression import zstd
from pathlib import Path


def measure(directory: Path, names: list[str]) -> dict[str, int]:
    total = 0
    options: dict[int, int] = {
        zstd.CompressionParameter.compression_level: 19,
        zstd.CompressionParameter.window_log: 27,
        zstd.CompressionParameter.enable_long_distance_matching: 1,
    }
    with tempfile.TemporaryFile() as packed:
        with (
            zstd.open(packed, "wb", options=options) as compressed,
            tarfile.open(fileobj=compressed, mode="w|", format=tarfile.USTAR_FORMAT) as archive,
        ):
            for name in names:
                path = directory / name
                entry = tarfile.TarInfo(name)
                entry.size = path.stat().st_size
                entry.mode = 0o755
                with path.open("rb") as binary:
                    archive.addfile(entry, binary)
                total += entry.size
        return {"executable_bytes": total, "tar_zstd_bytes": packed.tell()}


def main() -> None:
    parser = argparse.ArgumentParser(description="Compare two deterministic CLI payload archives.")
    parser.add_argument("candidate", type=Path)
    parser.add_argument("reference", type=Path)
    parser.add_argument("commands", nargs="+")
    args = parser.parse_args()
    names = sorted(args.commands)
    if any(n in {"", ".", ".."} or Path(n).name != n for n in names) or len(names) != len(
        set(names)
    ):
        parser.error("supply distinct command names without paths")
    print(
        json.dumps(
            {
                "zstd": zstd.zstd_version,
                "commands": names,
                "candidate": measure(args.candidate, names),
                "reference": measure(args.reference, names),
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
