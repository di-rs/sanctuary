"""A finished step must prove that SQL and the journal both settled."""

import asyncio
import json
import shutil
import time
from dataclasses import replace
from datetime import UTC, datetime
from pathlib import Path
from types import SimpleNamespace
from typing import cast
from unittest.mock import AsyncMock
from uuid import uuid4

import pytest
from boxie.dispatch.operations import CleanupPending, LifecycleOperations
from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import EnsureRequest, SupervisorObservation
from boxie.domain.models import SandboxState, TerminationReason
from boxie.persistence.start_guard import PostgresStartGuard
from boxie.sandbox.execution.supervisor import Supervisor
from boxie_test_support.dependencies import postgres_dsn as postgres_dsn
from boxie_test_support.dependencies import postgres_server as postgres_server
from boxie_test_support.execution import Daemon
from database_support import OWNER, counts, database, upload

pytestmark = pytest.mark.integration


@pytest.mark.parametrize("completion", ["remove", "facts"])
def test_cleanup_completion_waits_for_sessions_before_forgetting_journal(
    postgres_dsn: str, tmp_path: Path, completion: str
) -> None:
    async def exercise() -> None:
        async with database(postgres_dsn, tmp_path) as (life, artifacts, sessions, config):
            sandbox = await life.submit(OWNER, "cleanup-completion", await upload(artifacts))
            daemon = Daemon()
            supervisor = Supervisor(
                config,
                daemon,
                artifacts.path,
                PostgresStartGuard(sessions),
                lambda: datetime.now(UTC),
                time.monotonic,
            )
            operations = LifecycleOperations(life, supervisor)
            finish = getattr(operations, completion)
            try:
                await operations.ensure(sandbox.id)
                record = supervisor.records[sandbox.id]
                with supervisor.terminal_session(record.ref):
                    await life.terminate(OWNER, sandbox.id, TerminationReason.REQUESTED)
                    if completion == "facts":
                        assert await life.record_observation(
                            await supervisor.remove(record.ref, TerminationReason.REQUESTED)
                        )
                    with pytest.raises(CleanupPending, match="cleanup pending"):
                        await finish(sandbox.id)
                    assert (await counts(sessions))[1:3] == (0, 0)
                    assert not daemon.resources
                    assert sandbox.id in supervisor.records
                    assert len(json.loads(supervisor.journal.path.read_bytes())["records"]) == 1
                await finish(sandbox.id)
                assert not supervisor.records and not supervisor.executions
                assert json.loads(supervisor.journal.path.read_bytes())["records"] == []
                await finish(sandbox.id)
                assert daemon.creates == 1
            finally:
                await supervisor.close()

    asyncio.run(exercise())


def test_a_sandbox_whose_journal_and_profiles_were_lost_with_its_host_is_ended(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with database(postgres_dsn, tmp_path) as (life, artifacts, sessions, config):
            sandbox = await life.submit(OWNER, "lost-host", await upload(artifacts))

            def supervisor() -> Supervisor:
                return Supervisor(
                    config,
                    Daemon(),
                    artifacts.path,
                    PostgresStartGuard(sessions),
                    lambda: datetime.now(UTC),
                    time.monotonic,
                )

            lost = supervisor()
            replacement = None
            try:
                before = LifecycleOperations(life, lost)
                request = await life.load_request(sandbox.id)
                await before._bind(request)
                with pytest.raises(BoxieError, match="stop must be committed"):
                    await lost.initialize(EnsureRequest.from_request(request), cleanup=True)
                await before.ensure(sandbox.id)
                shutil.rmtree(config.data_dir)
                profiles = json.loads(config.profiles_file.read_bytes())
                for profile in profiles.values():
                    profile["image_digest"] = "sha256:" + "9" * 64
                config.profiles_file.write_text(json.dumps(profiles))
                replacement = supervisor()
                operations = LifecycleOperations(life, replacement)
                await operations.inspect_and_renew(sandbox.id)
                assert (await operations.facts(sandbox.id)).desired_stop
                view = await life.get(OWNER, sandbox.id)
                assert view.reason == TerminationReason.SUPERVISOR_RESTART
                await operations.remove(sandbox.id)
                assert (await operations.facts(sandbox.id)).cleaned
            finally:
                await lost.close()
                if replacement is not None:
                    await replacement.close()

    asyncio.run(exercise())


def test_removal_retries_until_terminal_report_is_persisted(
    postgres_dsn: str, tmp_path: Path
) -> None:
    async def exercise() -> None:
        async with database(postgres_dsn, tmp_path) as (life, artifacts, sessions, config):
            sandbox = await life.submit(OWNER, "stale-removal", await upload(artifacts))
            await life.terminate(OWNER, sandbox.id, TerminationReason.REQUESTED)
            boot = uuid4()
            assert await life.bind_supervisor_boot(
                OWNER, config.identity, sandbox.id, 1, None, boot
            )
            pending = SupervisorObservation(
                sandbox.id,
                OWNER,
                config.identity,
                1,
                boot,
                2,
                datetime.now(UTC),
                SandboxState.TERMINATING,
                True,
                cleanup_pending=True,
            )
            assert await life.record_observation(pending)
            stale = replace(
                pending,
                event_version=1,
                state=SandboxState.TERMINATED,
                resource_present=False,
                cleanup_pending=False,
                removal_confirmed=True,
            )
            control = SimpleNamespace(
                boot_id=boot,
                config=config,
                records={},
                initialize=AsyncMock(),
                recover=AsyncMock(return_value=False),
                remove=AsyncMock(side_effect=[stale, replace(stale, event_version=3)]),
            )
            operations = LifecycleOperations(life, cast(Supervisor, control))
            with pytest.raises(CleanupPending, match="cleanup pending"):
                await operations.remove(sandbox.id)
            assert await counts(sessions) == (1, 1, 1, 2)
            await operations.remove(sandbox.id)
            assert await counts(sessions) == (1, 0, 0, 2)

    asyncio.run(exercise())


def test_cleanup_observations_do_not_grow_commands(postgres_dsn: str, tmp_path: Path) -> None:
    from boxie.persistence.models import Outbox
    from sqlalchemy import func
    from sqlmodel import col, select

    async def exercise() -> None:
        async with database(postgres_dsn, tmp_path) as (life, artifacts, sessions, config):
            sandbox = await life.submit(OWNER, "cleanup-notifications", await upload(artifacts))
            boot = uuid4()
            assert await life.bind_supervisor_boot(
                OWNER, config.identity, sandbox.id, 1, None, boot
            )
            await life.terminate(OWNER, sandbox.id, TerminationReason.REQUESTED)
            for version in range(1, 5):
                assert await life.record_observation(
                    SupervisorObservation(
                        sandbox.id,
                        OWNER,
                        config.identity,
                        1,
                        boot,
                        version,
                        datetime.now(UTC),
                        SandboxState.TERMINATING,
                        True,
                        cleanup_pending=True,
                    )
                )
            async with sessions() as session:
                commands = (await session.exec(select(func.count(col(Outbox.id))))).one()
            assert commands == 2  # Admission + SQL stop commit; cleanup retries need no signals.
            assert await counts(sessions) == (1, 1, 1, 2)
            assert (await life.get(OWNER, sandbox.id)).cleanup_pending

    asyncio.run(exercise())
