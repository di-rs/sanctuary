from __future__ import annotations

import argparse
import hashlib
import io
import json
import tarfile
import tempfile
from compression import zstd
from pathlib import Path
from typing import TypedDict


class Executable(TypedDict):
    bytes: int
    sha256: str


class Measurement(TypedDict):
    executable_bytes: int
    tar_zstd_bytes: int
    executables: dict[str, Executable]


def measure(directory: Path, names: list[str]) -> Measurement:
    executables: dict[str, Executable] = {}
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
                # Hash and archive the same bytes, even if a build replaces the input.
                content = path.read_bytes()
                entry.size = len(content)
                executables[name] = {
                    "bytes": entry.size,
                    "sha256": hashlib.sha256(content).hexdigest(),
                }
                entry.mode = 0o755
                archive.addfile(entry, io.BytesIO(content))
                total += entry.size
        return {
            "executable_bytes": total,
            "tar_zstd_bytes": packed.tell(),
            "executables": executables,
        }


def main() -> None:
    parser = argparse.ArgumentParser(description="Compare two deterministic CLI payload archives.")
    parser.add_argument("candidate", type=Path)
    parser.add_argument("reference", type=Path)
    parser.add_argument("commands", nargs="+")
    parser.add_argument("--candidate-revision", required=True)
    parser.add_argument("--candidate-profile", required=True)
    parser.add_argument(
        "--reference-identity", required=True, help="Reference package version or image digest"
    )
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
                "candidate": {
                    "revision": args.candidate_revision,
                    "profile": args.candidate_profile,
                    **measure(args.candidate, names),
                },
                "reference": {
                    "identity": args.reference_identity,
                    **measure(args.reference, names),
                },
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
