"""Run each automatic Linux reference comparison declared by the staged CLI catalogs."""

import os
import subprocess
import sys
import tomllib
from pathlib import Path


def main(binaries: Path, packages: Path) -> None:
    count = 0
    for catalog in sorted(packages.glob("*/tests/cases.toml")):
        with catalog.open("rb") as source:
            suite = tomllib.load(source)
        linux = {
            key: value["program"]
            for key, value in suite.get("references", {}).items()
            if value["platform"] == "linux"
        }
        for key, program in linux.items():
            path = Path(program)
            if not path.is_file() or not os.access(path, os.X_OK):
                raise SystemExit(f"{catalog}: unavailable Linux reference {key}: {path}")
            print(f"{catalog}: Linux reference {key}: {path}", flush=True)
        for case in suite.get("cases", []):
            origin = case.get("origin", {})
            key = origin.get("reference", suite.get("reference"))
            if key not in linux or "manual" in origin or case.get("execution") == "rust":
                continue
            print(f"{suite['binary']} / {case['name']} against {linux[key]}", flush=True)
            subprocess.run(
                [
                    binaries / "cli-testing",
                    "--suite",
                    catalog,
                    "compare",
                    "--candidate",
                    binaries / suite["binary"],
                    "--case",
                    case["name"],
                ],
                check=True,
            )
            count += 1
    if count == 0:
        raise SystemExit(f"{packages}: no automatic Linux reference cases selected")
    print(f"Checked {count} declared Linux reference cases", flush=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
