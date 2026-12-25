"""Manage the playground, or a real Boxie, for one Sanctuary worktree."""

import argparse
import subprocess
import sys
from pathlib import Path

from .boxie import BoxieStack
from .stack import DevError, Stack, docker_ready, repository


def parser() -> argparse.ArgumentParser:
    command = argparse.ArgumentParser(description=__doc__)
    command.add_argument("--root", type=Path, default=Path.cwd(), help="checkout or worktree path")
    sub = command.add_subparsers(dest="action", required=True)
    for name in ("up", "start"):
        start = sub.add_parser(name, help="build and start this worktree's stack")
        start.add_argument("--no-build", action="store_true", help="reuse existing images")
        if name == "up":
            start.add_argument("--detach", action="store_true", help="return after readiness")
    sub.add_parser("build", help="build images with console progress")
    logs = sub.add_parser("logs", help="follow this worktree's logs")
    logs.add_argument("--no-follow", action="store_true")
    for name, help_text in [
        ("status", "show services, health, and ports"),
        ("url", "print the currently assigned playground URL"),
        ("down", "remove this worktree's stack and disposable data"),
        ("config", "print the resolved Compose configuration"),
        ("doctor", "check Docker, context, and Compose configuration"),
    ]:
        sub.add_parser(name, help=help_text)
    boxie_parser(sub.add_parser("boxie", help="run jobs in a real local Boxie"))
    return command


def boxie_parser(command: argparse.ArgumentParser) -> None:
    sub = command.add_subparsers(dest="boxie", required=True)
    start = sub.add_parser("up", help="build and start Boxie, PostgreSQL and Temporal")
    start.add_argument("--no-build", action="store_true", help="reuse existing images")
    for name, help_text in [
        ("run", "run a script as a job; see run --help"),
        ("wait", "rejoin a job by ID; see wait --help"),
        ("box", "manage boxes, which keep files between runs; see box --help"),
    ]:
        # The Boxie client owns every argument, including --help.
        sub.add_parser(name, help=help_text, add_help=False)
    restart = sub.add_parser("restart", help="restart the supervisor while jobs keep running")
    restart.add_argument("--crash", action="store_true", help="kill it instead of stopping it")
    logs = sub.add_parser("logs", help="follow the API and supervisor logs")
    logs.add_argument("--no-follow", action="store_true")
    sub.add_parser("status", help="show services, health, and ports")
    sub.add_parser("down", help="stop everything and delete this stack's jobs and data")


def boxie(root: Path, args: argparse.Namespace, client: list[str]) -> int:
    stack = BoxieStack(root)
    match args.boxie:
        case "up":
            stack.start(build=not args.no_build)
        case "run" | "wait" | "box":
            return stack.client(args.boxie, *client)
        case "restart":
            stack.restart(crash=args.crash)
        case "logs":
            follow = [] if args.no_follow else ["--follow"]
            stack.run("logs", *follow, "--tail", "100", "api", "supervisor")
        case "status":
            stack.run("ps", "--all")
        case _:
            stack.down()
    return 0


def main() -> int:
    cli = parser()
    args, client = cli.parse_known_args()
    if client and not (args.action == "boxie" and args.boxie in {"run", "wait", "box"}):
        cli.error("unrecognized arguments: " + " ".join(client))
    try:
        root = repository(args.root)
        docker_ready(daemon=args.action != "config")
        if args.action == "boxie":
            return boxie(root, args, client)
        stack = Stack(root)
        match args.action:
            case "up" | "start":
                stack.start(build=not args.no_build)
                if args.action == "up" and not args.detach:
                    print(
                        "Following logs. Ctrl+C stops viewing; local-dev down stops services.",
                        flush=True,
                    )
                    stack.run("logs", "--follow", "--tail", "100")
            case "build":
                stack.run("--progress", "plain", "build")
            case "logs":
                stack.run("logs", *([] if args.no_follow else ["--follow"]), "--tail", "100")
            case "status":
                print(f"Worktree: {stack.root}\nCompose project: {stack.project}", flush=True)
                stack.run("ps", "--all")
            case "url":
                print(stack.url())
            case "down":
                stack.run("down", "--volumes")
            case "config":
                stack.run("config")
            case "doctor":
                subprocess.run(["docker", "context", "show"], check=True)
                subprocess.run(["docker", "version"], check=True)
                stack.run("config", "--quiet")
                print(f"Ready to start {stack.project} from {stack.root}.")
            case _:
                cli.error(f"unknown command {args.action}")
        return 0
    except KeyboardInterrupt:
        print("Interrupted.", file=sys.stderr)
        if args.action in {"up", "start", "logs"}:
            print("Use local-dev down to stop this worktree's stack.", file=sys.stderr)
        return 130
    except (DevError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"{cli.prog}: {error}", file=sys.stderr)
        return 1
