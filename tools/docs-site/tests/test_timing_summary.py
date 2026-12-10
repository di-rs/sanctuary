"""Check the published timing summary against the paired CSV samples."""

import csv
import re
from pathlib import Path
from statistics import median

DOCS = Path(__file__).resolve().parents[3] / "docs"


def test_report_counts_paired_medians() -> None:
    paired = faster = 0
    for name in ("2026-12-09-macos-arm64", "2026-12-09-macos-arm64-additional"):
        runs: dict[tuple[str, str, str], dict[str, float]] = {}
        with (DOCS / "measurements" / f"{name}.csv").open(newline="") as stream:
            for row in csv.DictReader(stream):
                key = (row["command"], row["workload"], row["comparison"])
                samples = [
                    int(value)
                    for field, value in row.items()
                    if field.startswith("wall_ns_") and value
                ]
                runs.setdefault(key, {})[row["role"]] = median(samples)
        for timings in runs.values():
            if "reference" in timings:
                paired += 1
                faster += timings["candidate"] < timings["reference"]
    headline = re.search(
        r"Across (\d+) paired measurements in those series, Sanctuary had a lower median time in (\d+)",
        (DOCS / "cli-measurements.md").read_text(),
    )
    assert headline is not None
    assert (int(headline[1]), int(headline[2])) == (paired, faster)


if __name__ == "__main__":
    test_report_counts_paired_medians()
