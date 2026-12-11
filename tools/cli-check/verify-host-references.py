"""Compare staged CLI catalogs with independent references for the host OS."""

import json
import os
import shlex
import subprocess
import sys
import tomllib
from collections import Counter
from pathlib import Path


def main(binaries: Path, packages: Path) -> None:
    host = "macos" if sys.platform == "darwin" else sys.platform
    totals: Counter[str] = Counter()
    for catalog in sorted(packages.glob("*/tests/cases.toml")):
        with catalog.open("rb") as source:
            suite = tomllib.load(source)
        for key, reference in suite.get("references", {}).items():
            if reference["platform"] != host:
                continue
            path = Path(reference["program"])
            if not path.is_file() or not os.access(path, os.X_OK):
                raise SystemExit(f"{catalog}: unavailable {host} reference {key}: {path}")
            print(f"{catalog}: {key} uses {path}", flush=True)
        command = [
            str(binaries / "cli-testing"),
            "--suite",
            str(catalog),
            "compare",
            "--host-references",
            "--candidate",
            str(binaries / suite["binary"]),
        ]
        result = subprocess.run(
            [*command, "--json"], stdout=subprocess.PIPE, text=True, check=False
        )
        if result.returncode:
            print(result.stdout, file=sys.stderr)
            raise SystemExit(f"{catalog}: comparison failed. For details run {shlex.join(command)}")
        counts = json.loads(result.stdout)["data"]["selection"]
        totals.update(counts)
        print(
            f"{suite['binary']}: {counts['matched']}/{counts['selected']} matched, "
            f"{counts['skipped']} skipped",
            flush=True,
        )
    if not totals["matched"]:
        raise SystemExit(f"{packages}: no automatic {host} reference cases matched")
    print(
        f"{host}: {totals['matched']}/{totals['selected']} matched, {totals['skipped']} skipped",
        flush=True,
    )


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
