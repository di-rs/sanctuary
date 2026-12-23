"""Service boundaries of the one Compose file, and the server's update script."""

import json
import os
import subprocess
from pathlib import Path

import pytest

INFRA = Path(__file__).resolve().parents[1]


def test_services_see_only_their_own_secrets_and_stay_private() -> None:
    output = subprocess.run(
        [
            *("docker", "compose", "-p", "check", "-f", str(INFRA / "compose.yml")),
            *("config", "--format", "json"),
        ],
        env=os.environ | {"BOXIE_DATA_DIR": "/data", "BOXIE_PORT": "8090"},
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    configuration = json.loads(output)
    assert configuration["networks"]["internal"]["internal"] is True
    services = configuration["services"]
    published = {name for name, service in services.items() if service.get("ports")}
    assert published == {"api"}
    assert {port["host_ip"] for port in services["api"]["ports"]} == {"127.0.0.1"}
    for name, service in services.items():
        volumes = service.get("volumes", [])
        sources = {volume["source"] for volume in volumes}
        assert ("/var/run/docker.sock" in sources) == (name == "supervisor")
        for volume in volumes:
            if volume["source"] == "state" and name != "setup":
                assert volume["read_only"]
                assert volume["volume"]["subpath"] in {"api", "supervisor", "postgres", "temporal"}
        # Setup has no network. Only the API joins the network that publishes a port.
        networks = set(service.get("networks") or ())
        if name != "setup":
            assert networks == ({"internal", "published"} if name == "api" else {"internal"})


def git(directory: Path, *args: str) -> str:
    environment = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    environment |= {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
    identity = ("-c", "user.name=Test", "-c", "user.email=test@example.net")
    return subprocess.run(
        ["git", *identity, *args],
        cwd=directory,
        env=environment,
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()


@pytest.fixture
def server(tmp_path: Path) -> tuple[Path, Path]:
    """Return an upstream repository and the server's clone, with a recording apply script."""
    upstream, clone = tmp_path / "upstream", tmp_path / "clone"
    scripts = upstream / "infra/server"
    scripts.mkdir(parents=True)
    (scripts / "update.sh").write_bytes((INFRA / "server/update.sh").read_bytes())
    (scripts / "apply.sh").write_text('echo "$1" >>"$APPLIED"\nexit "${APPLY_STATUS:-0}"\n')
    git(upstream, "init", "--quiet", "--initial-branch", "master")
    git(upstream, "add", ".")
    git(upstream, "commit", "--quiet", "--message", "first")
    git(tmp_path, "clone", "--quiet", str(upstream), str(clone))
    return upstream, clone


def test_update_applies_each_infra_change_until_it_succeeds(
    server: tuple[Path, Path], tmp_path: Path
) -> None:
    upstream, clone = server
    log = tmp_path / "applied"

    def update(status: int = 0) -> int:
        environment = os.environ | {"APPLIED": str(log), "APPLY_STATUS": str(status)}
        command = ["bash", str(clone / "infra/server/update.sh")]
        return subprocess.run(command, env=environment, check=False).returncode

    def commit(path: str) -> None:
        (upstream / path).write_text("changed\n")
        git(upstream, "add", ".")
        git(upstream, "commit", "--quiet", "--message", path)

    assert update(status=1) == 1
    assert update() == 0
    assert update() == 0
    commit("README.md")
    assert update() == 0
    assert len(log.read_text().splitlines()) == 2
    commit("infra/release.env")
    assert update() == 0
    first, second, third = log.read_text().splitlines()
    assert first == second != third
    assert third == git(upstream, "rev-parse", "HEAD:infra")
