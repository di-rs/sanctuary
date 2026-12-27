"""The box backup process. It reaches the storage and never the Docker socket."""

import argparse
import asyncio
import signal
import sys
from pathlib import Path
from uuid import UUID


def _arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Back up saved boxes, or restore lost ones")
    parser.add_argument("--dsn-file", type=Path, required=True)
    parser.add_argument("--data-dir", type=Path, required=True, help="the supervisor's data_dir")
    parser.add_argument("--repository", required=True, help="a restic repository address")
    parser.add_argument("--password-file", type=Path, required=True)
    parser.add_argument("--credentials-file", type=Path, help="storage keys in AWS format")
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("run", help="back up each box after its runs until stopped")
    actions.add_parser("list", help="print each box that has a copy and when it was made")
    restore = actions.add_parser("restore", help="bring back boxes whose files are missing")
    restore.add_argument("--box", type=UUID, action="append", default=[], help="only this box")
    return parser.parse_args()


async def _perform(args: argparse.Namespace) -> bool:
    from boxie.backup.boxes import BoxBackups
    from boxie.backup.restic import Restic
    from boxie.bootstrap.dependencies import database_for
    from boxie.persistence.box_backups import BoxBackupRecords

    restic = Restic(
        args.repository,
        args.password_file,
        args.data_dir / "box-backups" / "cache",
        args.credentials_file,
    )
    if args.action == "list":
        for box, snapshot in (await restic.latest()).items():
            print(box, snapshot.time.isoformat(timespec="seconds"))
        return True
    async with database_for(args.dsn_file) as sessions:
        backups = BoxBackups(BoxBackupRecords(sessions), restic, args.data_dir)
        if args.action == "restore":
            return await backups.restore(args.box, lambda box, result: print(box, result))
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
        except ResticError as error:
            sys.exit(str(error))

    from boxie.observability.logging import process_logging
    from boxie.observability.telemetry.logging import run_process

    def run() -> None:
        asyncio.run(_perform(args))

    run_process(process_logging("box-backup"), run)
