"""Isolated production-image deployment harness. No dev server and no silent skips.

Run with ``uv run python packages/boxie/tests/run_integration.py``.
Only this harness's randomly named projects and volumes are removed.
"""

import argparse
import json
import os
import secrets
import socket
import subprocess
from pathlib import Path
from typing import Any, Protocol
from uuid import uuid4

import yaml

ROOT = Path(__file__).parents[3]


def command(args: list[str], *, env: dict[str, str] | None = None) -> str:
    result = subprocess.run(
        args, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=240
    )
    if result.returncode:
        raise RuntimeError(f"command failed: {args[:4]}\n{result.stdout}")
    return result.stdout.strip()


class CommandRunner(Protocol):
    def __call__(self, args: list[str], *, env: dict[str, str] | None = None) -> str: ...


class ProductionStack:
    def __init__(self, root: Path, *, command_runner: CommandRunner | None = None) -> None:
        self._command_runner = command_runner or command
        self.root = root
        self.name = "boxie-integration-" + uuid4().hex[:12]
        self.postgres = self.name + "-postgres"
        self.network_id: str | None = None
        self.env = dict(os.environ)
        self.env.update(
            {key: secrets.token_hex(24) for key in ("POSTGRES_PASSWORD", "BOXIE_DB_PASSWORD")}
        )
        self.env.update(BOXIE_CONTROL_NETWORK=self.name)
        self.pg_port = ""
        self.evidence: dict[str, Any] = {}

    def command(self, args: list[str], *, env: dict[str, str] | None = None) -> str:
        return self._command_runner(args, env=self.env if env is None else env)

    def compose(self, *args: str) -> str:
        return self.command(
            [
                "docker",
                "compose",
                "--project-name",
                self.postgres,
                "--file",
                str(ROOT / "packages/boxie/native-test/postgres/compose.yml"),
                "--file",
                str(self.root / "postgres-override.yml"),
                *args,
            ],
            env=self.env,
        )

    def write_overrides(self) -> None:
        # The published port must survive the process kill/start in native scenarios.
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = reservation.getsockname()[1]
        # Dependency diagnostics remain local and bounded during journal faults.
        override = {
            "services": {
                "postgres": {
                    "ports": [f"127.0.0.1:{port}:5432"],
                    "logging": {
                        "driver": "local",
                        "options": {
                            "mode": "non-blocking",
                            "max-buffer-size": "4m",
                            "max-size": "10m",
                            "max-file": "3",
                        },
                    },
                }
            }
        }
        (self.root / "postgres-override.yml").write_text(
            yaml.safe_dump(override).replace("logging:", "logging: !override")
        )

    def start(self) -> None:
        self.write_overrides()
        # The harness owns this external bridge separately from the Compose project.
        # Host-side SQL clients require a non-internal disposable bridge.
        self.network_id = self.command(
            ["docker", "network", "create", "--label", f"boxie.integration={self.name}", self.name]
        )
        self.compose("up", "--detach", "--wait", "--wait-timeout", "90")
        self.pg_port = self.compose("port", "postgres", "5432").rsplit(":", 1)[1]
        self.evidence = {
            "server": self.command(
                ["docker", "version", "--format", "{{.Server.Version}} {{.Server.Arch}}"]
            ),
        }
        (self.root / "evidence.json").write_text(json.dumps(self.evidence, indent=2))

    def close(self) -> None:
        failures: list[str] = []
        if (self.root / "postgres-override.yml").exists():
            try:
                self.compose("down", "--volumes", "--remove-orphans")
            except Exception as error:
                failures.append(str(error))
        if self.network_id is not None:
            try:
                item = json.loads(self.command(["docker", "network", "inspect", self.network_id]))[
                    0
                ]
                if (
                    item["Id"] != self.network_id
                    or item["Name"] != self.name
                    or item.get("Labels", {}).get("boxie.integration") != self.name
                ):
                    raise RuntimeError("refusing cleanup of foreign control network")
                self.command(["docker", "network", "rm", self.network_id])
                self.network_id = None
            except Exception as error:
                failures.append(str(error))
        if failures:
            raise RuntimeError("; ".join(failures))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", choices=["runsc"])
    parser.add_argument("pytest_args", nargs="*")
    args = parser.parse_args()
    selected = (
        ["packages/boxie/tests/integration/test_lifecycle.py"]
        if args.runtime
        else [
            "packages/boxie/tests/test_postgres.py",
            "packages/boxie/tests/test_dispatch.py",
            "packages/boxie/tests/test_migrations.py",
            "packages/boxie/tests/test_observability_lifecycle.py",
            "packages/boxie/tests/test_observability_logging.py",
        ]
    )
    raise SystemExit(
        subprocess.call(
            [
                "uv",
                "run",
                "pytest",
                "-m",
                "integration",
                *selected,
                *args.pytest_args,
            ]
        )
    )


if __name__ == "__main__":
    main()
