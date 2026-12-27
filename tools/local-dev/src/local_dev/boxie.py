"""Run a real Boxie for one worktree: API, supervisor, PostgreSQL and sandboxes."""

import json
import os
import subprocess
import sys
from pathlib import Path

from .stack import DevError, compose, project_name


def docker_output(*args: str) -> str:
    return subprocess.run(
        ["docker", *args], check=True, text=True, stdout=subprocess.PIPE
    ).stdout.strip()


class BoxieStack:
    def __init__(self, root: Path) -> None:
        self.root = root
        self.project = project_name(root) + "-boxie"
        self.manifest = root / "infra/compose.yml"

    def run(self, *args: str, capture: bool = False, env: dict[str, str] | None = None) -> str:
        return compose(self.root, self.project, self.manifest, *args, capture=capture, env=env)

    def _environment(self) -> dict[str, str]:
        info = json.loads(docker_output("info", "--format", "{{json .}}"))
        isolated = "runsc" in info["Runtimes"]
        if not isolated:
            print(
                "gVisor (runsc) is not registered with this Docker engine. Sandboxes will share "
                "its kernel, so run only code you trust.",
                file=sys.stderr,
            )
        images = {
            f"BOXIE_{name.upper()}_IMAGE_ID": docker_output(
                "image", "inspect", "--format", "{{.Id}}", f"{self.project}-{name}"
            )
            for name in ("job", "terminal")
        }
        return {
            "BOXIE_RUNTIME": "runsc" if isolated else "runc",
            "BOXIE_DATA_DIR": f"{info['DockerRootDir']}/volumes/{self.project}_data/_data",
            **images,
        }

    def start(self, *, build: bool) -> None:
        print(f"Worktree: {self.root}\nCompose project: {self.project}", flush=True)
        if build:
            self.run("--profile", "images", "--progress", "plain", "build")
        try:
            self.run(
                *("up", "-d", "--remove-orphans", "--wait", "--wait-timeout", "240"),
                env=self._environment(),
            )
        except subprocess.CalledProcessError:
            self.run("ps", "--all")
            self.run("logs", "--tail", "60")
            raise
        print(f"Ready: {self.url()}\nTry: sdev boxie run SCRIPT", flush=True)

    def url(self) -> str:
        try:
            address = self.run("port", "api", "8090", capture=True).strip()
        except subprocess.CalledProcessError:
            address = ""
        if not address.startswith("127.0.0.1:"):
            raise DevError("Boxie is not running. Start it with sdev boxie up.")
        return f"http://{address}"

    def client(self, *args: str) -> int:
        """Run the job client on the host, holding this stack's own consumer secret."""
        environment = dict(os.environ)
        if not {"-h", "--help"} & set(args):
            environment["BOXIE_URL"] = self.url()
            token = self.run("exec", "-T", "api", "cat", "/state/consumer", capture=True)
            environment["BOXIE_TOKEN"] = token.strip()
        command = ["uv", "run", "--quiet", "--locked", "--no-dev", "--project", str(self.root)]
        command += ["--package", "boxie", "--", "boxie", *args]
        return subprocess.run(command, env=environment, check=False).returncode

    def restart(self, *, crash: bool) -> None:
        if crash:
            self.run("kill", "--signal", "KILL", "supervisor")
            self.run("start", "supervisor")
        else:
            self.run("restart", "supervisor")

    def down(self) -> None:
        self.run("stop", "supervisor", "api")
        # Jobs outlive the supervisor, and Compose does not know the containers it created.
        sandboxes = docker_output("ps", "-aq", "--filter", f"label=boxie.host={self.project}")
        if sandboxes:
            docker_output("rm", "--force", *sandboxes.split())
        boxes = docker_output("volume", "ls", "-q", "--filter", f"label=boxie.host={self.project}")
        if boxes:
            docker_output("volume", "rm", *boxes.split())
        self.run("down", "--volumes")
