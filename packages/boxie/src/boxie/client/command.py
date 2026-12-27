"""Run a shell script as a Boxie job and collect its output, files and exit code."""

import argparse
import os
import sys
from datetime import datetime
from pathlib import Path
from uuid import UUID, uuid4

import httpx

from boxie.client.jobs import (
    JobClient,
    JobError,
    JobOutcome,
    pack,
    prepare_directory,
    read_tree,
    save_files,
)

FAILURE = 125


def parser() -> argparse.ArgumentParser:
    command = argparse.ArgumentParser(
        prog="boxie",
        description=__doc__,
        epilog="BOXIE_URL and BOXIE_TOKEN name the API and the consumer secret. The exit code is "
        f"the script's own, or {FAILURE} if Boxie has no result to report.",
    )
    actions = command.add_subparsers(dest="action", required=True)
    run = actions.add_parser("run", help="submit a script, wait for it and print its output")
    run.add_argument("script", type=Path, help="script for Shish in Bash mode")
    run.add_argument(
        "--input",
        action="append",
        default=[],
        type=Path,
        metavar="FILE",
        help="also send FILE; the script reads it at /opt/artifact/NAME",
    )
    run.add_argument(
        "--directory",
        type=Path,
        metavar="DIR",
        help="also send every file under DIR; the script reads them under /opt/artifact",
    )
    run.add_argument("--key", help="name this submission; repeating it never runs the script twice")
    run.add_argument("--detach", action="store_true", help="print the job ID and return")
    run.add_argument("--box", type=UUID, help="run in this saved box; its files are in /workspace")
    run.add_argument(
        "--dry-run",
        action="store_true",
        help="run on a copy of the box and print what would change; the box stays as it is",
    )
    wait = actions.add_parser("wait", help="wait for a submitted job and print its output")
    wait.add_argument("job", type=UUID)
    for action in (run, wait):
        action.add_argument(
            "--files",
            type=Path,
            metavar="DIR",
            help="save what the job wrote to $BOXIE_OUTPUT into this new or empty directory",
        )
    box = actions.add_parser("box", help="manage saved boxes, which keep /workspace between runs")
    box_actions = box.add_subparsers(dest="box_action", required=True)
    create = box_actions.add_parser("create", help="create an empty box and print its ID")
    create.add_argument("--megabytes", type=int, metavar="N", help="size of the workspace")
    create.add_argument("--key", help="name this box; repeating it returns the same box")
    box_actions.add_parser(
        "list", help="print each box's ID, size, last use, current run and backup"
    )
    box_actions.add_parser("delete", help="delete a box and its files").add_argument(
        "id", type=UUID
    )
    return command


def report(job: UUID, outcome: JobOutcome, files: Path | None) -> int:
    for stream, content in ((sys.stdout, outcome.stdout), (sys.stderr, outcome.stderr)):
        stream.buffer.write(content)
        stream.buffer.flush()
    if outcome.truncated:
        print("boxie: output passed the limit; the rest was dropped", file=sys.stderr)
    if outcome.changes is not None:
        found = "the script would change:" if outcome.changes else "the script changes nothing"
        print(f"boxie: dry run, the box is unchanged; {found}", file=sys.stderr)
        for change in outcome.changes:
            # A script chooses these names, so they must not reach the terminal as control codes.
            path = "".join(
                letter if letter.isprintable() else ascii(letter)[1:-1] for letter in change["path"]
            )
            print(f"  {change['kind']:<9}{path}", file=sys.stderr)
        if outcome.changes_omitted:
            print("boxie: the list is incomplete", file=sys.stderr)
    if outcome.files_omitted:
        print("boxie: the job's files could not be saved; see the output limit", file=sys.stderr)
    if outcome.files is not None:
        if files is None:
            print(f"boxie: get the saved files with: boxie wait {job} --files DIR", file=sys.stderr)
        else:
            try:
                saved = save_files(outcome.files, files)
            except JobError, OSError:
                print(
                    f"boxie: try another directory with: boxie wait {job} --files DIR",
                    file=sys.stderr,
                )
                raise
            for name in saved:
                print(f"boxie: saved {files / name}", file=sys.stderr)
    return outcome.exit_code


def manage_box(args: argparse.Namespace, client: JobClient) -> int:
    match args.box_action:
        case "create":
            size = None if args.megabytes is None else args.megabytes * 1024 * 1024
            print(client.create_box(size, args.key or str(uuid4())))
        case "list":
            for box in client.boxes():
                megabytes = box["workspace_bytes"] // (1024 * 1024)
                saved = box.get("backed_up_at")
                current = saved is not None and datetime.fromisoformat(
                    saved
                ) >= datetime.fromisoformat(box["last_used_at"])
                print(
                    box["id"],
                    f"{megabytes}M",
                    box["last_used_at"],
                    box["run_id"] or "idle",
                    "backed-up" if current else "not-backed-up",
                )
        case _:
            client.delete_box(args.id)
    return 0


def execute(args: argparse.Namespace, client: JobClient) -> int:
    if args.action == "box":
        return manage_box(args, client)
    if args.files is not None:
        prepare_directory(args.files)
    if args.action == "run":
        if args.dry_run and args.box is None:
            raise JobError("a dry run needs --box")
        inputs = {path.name: path.read_bytes() for path in args.input}
        if len(inputs) != len(args.input):
            raise JobError("two input files have the same name; rename one")
        if args.directory:
            tree = read_tree(args.directory)
            if inputs.keys() & tree.keys():
                raise JobError("an input file is also in the directory; rename one")
            inputs |= tree
        archive = pack(args.script.read_bytes(), inputs)
        key = args.key or str(uuid4())
        try:
            job = client.submit(archive, key, args.box, dry_run=args.dry_run)
        except BaseException as error:
            if not (isinstance(error, JobError) and error.refused):
                print(
                    f"boxie: Boxie may have the job; retry safely with --key {key}", file=sys.stderr
                )
            raise
        if args.detach:
            print(job)
            return 0
        print(f"boxie: job {job}", file=sys.stderr, flush=True)
    else:
        job = args.job
    try:
        return report(job, client.wait(job), args.files)
    except KeyboardInterrupt:
        print(f"boxie: the job continues; rejoin it with: boxie wait {job}", file=sys.stderr)
        return 130


def main() -> int:
    args = parser().parse_args()
    try:
        url, token = os.environ["BOXIE_URL"], os.environ["BOXIE_TOKEN"]
    except KeyError as missing:
        print(f"boxie: set {missing.args[0]}", file=sys.stderr)
        return FAILURE
    try:
        with httpx.Client(
            base_url=url, headers={"Authorization": f"Bearer {token}"}, timeout=30
        ) as http:
            return execute(args, JobClient(http))
    except KeyboardInterrupt:
        return 130
    except (JobError, OSError, httpx.HTTPError) as error:
        print(f"boxie: {error}", file=sys.stderr)
    except Exception as error:
        print(f"boxie: unexpected reply from Boxie: {error!r}", file=sys.stderr)
    return FAILURE
