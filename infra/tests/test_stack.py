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
            *("--profile", "backup", "config", "--format", "json"),
        ],
        env=os.environ
        | {"BOXIE_DATA_DIR": "/data", "BOXIE_PORT": "8090", "BACKUP_CONFIG": "/etc/backup"},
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
                assert volume["volume"]["subpath"] in {
                    "api",
                    "supervisor",
                    "postgres",
                    "backup",
                }
            # The copier reaches the internet, so it gets the boxes and nothing else of the data.
            if name == "box-backup" and volume["source"] == "data":
                assert volume["volume"]["subpath"] == "boxes"
        # Only the copier and nothing else sees its login, and it sees no other.
        state = {
            volume["volume"]["subpath"]
            for volume in volumes
            if volume["source"] == "state" and name != "setup"
        }
        assert ("backup" in state) == (name == "box-backup")
        assert len(state) <= 1
        assert ("/etc/backup" in sources) == (name == "box-backup")
        # Setup has no network. The API publishes a port, and the box copier reaches storage.
        networks = set(service.get("networks") or ())
        if name != "setup":
            extra = {"api": {"published"}, "box-backup": {"outbound"}}.get(name, set())
            assert networks == {"internal"} | extra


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


def write_script(path: Path, text: str) -> None:
    path.write_text("#!/bin/sh\n" + text)
    path.chmod(0o755)


@pytest.fixture
def server(tmp_path: Path) -> tuple[Path, Path]:
    """Return an upstream repository and the server's clone, with a recording apply script."""
    upstream, clone = tmp_path / "upstream", tmp_path / "clone"
    scripts = upstream / "infra/server"
    scripts.mkdir(parents=True)
    (scripts / "update.sh").write_bytes((INFRA / "server/update.sh").read_bytes())
    (scripts / "apply.sh").write_text(
        'echo "$(cat infra/version) $(grep IMAGE "$SANCTUARY_RELEASE_FILE")" >>"$APPLIED"\n'
        'exit "${APPLY_STATUS:-0}"\n'
    )
    (upstream / "infra/version").write_text("one")
    (upstream / "infra/release.env").write_text("BOXIE_SOURCE=\n")
    git(upstream, "init", "--quiet", "--initial-branch", "master")
    git(upstream, "add", ".")
    git(upstream, "commit", "--quiet", "--message", "first")
    git(tmp_path, "clone", "--quiet", str(upstream), str(clone))
    return upstream, clone


def test_update_applies_the_pinned_source_with_its_images_until_it_succeeds(
    server: tuple[Path, Path], tmp_path: Path
) -> None:
    upstream, clone = server
    log = tmp_path / "applied"
    log.touch()

    def update(status: int = 0) -> int:
        environment = os.environ | {"APPLIED": str(log), "APPLY_STATUS": str(status)}
        command = ["bash", str(clone / "infra/server/update.sh")]
        return subprocess.run(command, env=environment, check=False).returncode

    def commit(path: str, text: str) -> str:
        (upstream / path).write_text(text)
        git(upstream, "commit", "--quiet", "--all", "--message", path)
        return git(upstream, "rev-parse", "HEAD")

    def release(source: str, image: str) -> None:
        commit("infra/release.env", f"BOXIE_SOURCE={source}\nBOXIE_IMAGE={image}\n")

    first = git(upstream, "rev-parse", "HEAD")
    assert update() == 1
    second = commit("infra/version", "two")
    release(first, "a")
    assert update(status=1) == 1
    assert update() == 0
    assert update() == 0
    commit("infra/version", "three")
    assert update() == 0
    release(second, "b")
    assert update() == 0
    release(first, "a")
    assert update() == 0
    release(second, "b")
    assert update(status=1) == 1
    release(first, "a")
    assert update() == 0
    release("0" * 40, "c")
    assert update() == 1
    assert log.read_text().splitlines() == [
        "one BOXIE_IMAGE=a",
        "one BOXIE_IMAGE=a",
        "two BOXIE_IMAGE=b",
        "one BOXIE_IMAGE=a",
        "two BOXIE_IMAGE=b",
        "one BOXIE_IMAGE=a",
    ]


def test_apply_pulls_missing_images_and_starts_the_stack_with_their_ids(tmp_path: Path) -> None:
    log, tools = tmp_path / "log", tmp_path / "bin"
    tools.mkdir()
    write_script(
        tools / "docker",
        """case "$*" in
"image inspect --format"*) echo "sha256:$5" ;;
"image inspect present") ;;
"image inspect"*) exit 1 ;;
info*) echo /docker ;;
pull*) echo "$*" >>"$LOG" ;;
compose*) echo "${COMPOSE_PROFILES:+profile=$COMPOSE_PROFILES }$* $BOXIE_JOB_IMAGE_ID $BOXIE_DATA_DIR $BOXIE_PORT" >>"$LOG" ;;
esac
""",
    )
    release = tmp_path / "release.env"
    release.write_text("BOXIE_IMAGE=present\nBOXIE_JOB_IMAGE=job\nBOXIE_TERMINAL_IMAGE=present\n")
    environment = os.environ | {
        "PATH": f"{tools}:{os.environ['PATH']}",
        "LOG": str(log),
        "SANCTUARY_RELEASE_FILE": str(release),
        "SANCTUARY_BACKUP_CONFIG": str(tmp_path / "backup"),
    }
    command = ["bash", str(INFRA / "server/apply.sh"), "r1"]
    subprocess.run(command, env=environment, check=True, capture_output=True)
    pull, start = log.read_text().splitlines()
    assert pull == "pull --quiet job"
    assert start.startswith("compose --project-name sanctuary up --detach")
    assert start.endswith("sha256:job /docker/volumes/sanctuary_data/_data 8090")
    assert not start.startswith("profile")

    (tmp_path / "backup").mkdir()
    (tmp_path / "backup/settings").write_text("BACKUP_REPOSITORY=s3:https://storage/bucket\n")
    subprocess.run(command, env=environment, check=True, capture_output=True)
    assert log.read_text().splitlines()[-1].startswith("profile=backup compose")

    release.write_text("BOXIE_IMAGE=\n")
    result = subprocess.run(command, env=environment, check=False, capture_output=True, text=True)
    assert result.returncode
    assert "names no image" in result.stderr
