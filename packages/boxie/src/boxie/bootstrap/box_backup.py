"""The box backup process. It reaches the storage and never the Docker socket."""

import argparse
import asyncio
import signal
import stat
import sys
from pathlib import Path
from uuid import UUID


class SetupError(Exception):
    pass


def _arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Back up saved boxes, or restore lost ones")
    parser.add_argument("--dsn-file", type=Path, required=True)
    parser.add_argument("--boxes-dir", type=Path, required=True, help="boxes in data_dir")
    parser.add_argument("--repository", required=True, help="a restic repository address")
    parser.add_argument("--password-file", type=Path, required=True)
    parser.add_argument("--credentials-file", type=Path, help="storage keys in AWS format")
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("run", help="back up each box after its runs until stopped")
    actions.add_parser("list", help="print when each box was copied and whether that is current")
    restore = actions.add_parser("restore", help="bring back boxes whose files are missing")
    restore.add_argument("--box", type=UUID, action="append", default=[], help="only this box")
    return parser.parse_args()


def _require_private(path: Path) -> None:
    try:
        info = path.stat()
    except OSError as error:
        raise SetupError(f"{path}: {error.strerror}") from None
    if not stat.S_ISREG(info.st_mode) or info.st_mode & 0o077:
        raise SetupError(f"{path}: must be a regular file that only its owner can open")


async def _perform(args: argparse.Namespace) -> bool:
    from boxie.backup.boxes import CACHE, WORK, BoxBackups
    from boxie.backup.restic import Restic
    from boxie.bootstrap.dependencies import database_for
    from boxie.persistence.box_backups import BoxBackupRecords

    for path in (args.dsn_file, args.password_file, args.credentials_file):
        if path is not None:
            _require_private(path)
    restic = Restic(
        args.repository,
        args.password_file,
        args.boxes_dir / WORK / CACHE,
        args.credentials_file,
    )
    reported = 0

    def report(box: UUID, result: str) -> None:
        nonlocal reported
        reported += 1
        print(box, result)

    async with database_for(args.dsn_file) as sessions:
        backups = BoxBackups(BoxBackupRecords(sessions), restic, args.boxes_dir)
        if args.action != "run":
            if args.action == "restore":
                complete = await backups.restore(args.box, report)
            else:
                complete = await backups.review(report)
            if not reported:
                print("no boxes in the storage or the database", file=sys.stderr)
            return complete
        task = asyncio.current_task()
        assert task is not None
        asyncio.get_running_loop().add_signal_handler(signal.SIGTERM, task.cancel)
        try:
            await backups.run()
        except asyncio.CancelledError:
            pass
    return True


def main() -> None:
    args = _arguments()
    if args.action != "run":
        from boxie.backup.restic import ResticError

        try:
            sys.exit(0 if asyncio.run(_perform(args)) else 1)
        except (ResticError, SetupError) as error:
            sys.exit(str(error))

    from boxie.observability.logging import process_logging
    from boxie.observability.telemetry.logging import run_process

    def run() -> None:
        asyncio.run(_perform(args))

    run_process(process_logging("box-backup"), run)
