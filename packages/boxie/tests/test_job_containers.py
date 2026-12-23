"""Reconcile outstanding Docker operations before replacing a pre-start job container."""

import asyncio
from pathlib import Path
from types import SimpleNamespace
from typing import Any
from unittest.mock import AsyncMock

import pytest
from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import EnsureRequest
from boxie.domain.models import TerminationReason
from boxie.sandbox import capture_binary
from boxie.sandbox.execution.job import JobRunner
from boxie.sandbox.execution.sandbox import SandboxExecution
from boxie.sandbox.execution.supervisor import Supervisor
from boxie.temporal.activities import LifecycleActivities
from boxie.temporal.contracts import StopRequest
from boxie_test_support.execution import Daemon
from boxie_test_support.supervisor import Clock
from lifecycle_support import setup
from temporalio.exceptions import ApplicationError


@pytest.mark.parametrize("limits", [{"pids": 1}, {"nofile": 8}])
def test_small_profiles_reject_new_jobs_and_clean_legacy_admissions(
    tmp_path: Path, limits: dict[str, int]
) -> None:
    async def exercise() -> None:
        owner, request, docker, _, _ = await setup(tmp_path, is_job=True, limits=limits)
        with pytest.raises(BoxieError, match="job capture requires"):
            await owner.resolve_admission(request.spec)
        assert (
            owner.profiles.resolve_profile("shell", ("/bin/sh",), {}).limits
            == request.profile_snapshot.limits
        )
        activity = owner.executions[request.ref.id].activity
        assert activity is not None
        await activity
        observation = await owner.inspect(request.ref)
        assert (
            observation.removal_confirmed
            and observation.reason == TerminationReason.PROVISIONING_FAILED
        )
        assert docker.creates == 0 and not docker.started
        await owner.close()

    asyncio.run(exercise())


def test_retained_unstarted_container_is_upgraded_before_launch(tmp_path: Path) -> None:
    async def exercise() -> None:
        old, request, docker, clock, guard = await setup(tmp_path, is_job=True)
        old.jobs = AsyncMock(spec=JobRunner)
        activity = old.executions[request.ref.id].activity
        assert activity is not None
        await activity
        name = old.records[request.ref.id].name
        legacy = docker.resources[name].model_copy(update={"capture_ready": False})
        docker.resources[name] = legacy
        runner = AsyncMock(spec=JobRunner)
        replacement = Supervisor(
            old.config, docker, old.artifact_path, guard, clock, clock.monotonic, jobs=runner
        )
        await replacement.start()
        try:
            with pytest.raises(BoxieError, match="removal pending"):
                await replacement.ensure_ready(request)
            runner.launch.assert_not_awaited()
            upgraded = await replacement.ensure_ready(request)
            assert upgraded.container_id is not None and upgraded.container_id != legacy.id
            assert docker.deleted_ids == [legacy.id] and docker.creates == 2
            runner.launch.assert_awaited_once_with(
                replacement.executions[request.ref.id], upgraded.container_id
            )
        finally:
            await replacement.close()

    asyncio.run(exercise())


def test_capture_install_failure_precedes_docker_create(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        owner, request, docker, _, _ = await setup(tmp_path, is_job=True)

        def full_volume(*args: Any, **kwargs: Any) -> None:
            raise OSError("capture volume full")

        monkeypatch.setattr(capture_binary, "atomic_write", full_volume)
        activity = owner.executions[request.ref.id].activity
        assert activity is not None
        await activity
        observation = await owner.inspect(request.ref)
        assert observation.reason == TerminationReason.PROVISIONING_FAILED
        assert observation.removal_confirmed and not observation.cleanup_pending
        assert not owner.records[request.ref.id].creation_uncertain
        assert docker.creates == 0
        await owner.close()

    asyncio.run(exercise())


@pytest.mark.parametrize("stop_first", [True, False], ids=["stop", "adopt"])
def test_missing_create_survives_redelivery_and_late_arrival(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, stop_first: bool
) -> None:
    async def exercise() -> None:
        old, request, docker, clock, guard = await setup(tmp_path, is_job=True)
        release = docker.create_gate = asyncio.Event()
        create = docker.create
        daemon_task: asyncio.Task[None] | None = None

        async def delayed_create(name: str, config: dict[str, Any]) -> None:
            nonlocal daemon_task
            if daemon_task is not None:
                pytest.fail("replacement issued another create")
            daemon_task = asyncio.create_task(create(name, config))
            await asyncio.shield(daemon_task)

        monkeypatch.setattr(docker, "create", delayed_create)
        await docker.create_entered.wait()
        await old.close()
        runner = AsyncMock(spec=JobRunner)
        replacement = Supervisor(
            old.config, docker, old.artifact_path, guard, clock, clock.monotonic, jobs=runner
        )
        await replacement.start()
        try:
            for _ in range(2):
                with pytest.raises(BoxieError, match="creation pending"):
                    await replacement.ensure_ready(request)
            assert docker.creates == 1 and not docker.started
            if stop_first:
                stopped = await replacement.remove(request.ref, TerminationReason.REQUESTED)
                assert stopped.cleanup_pending and not stopped.removal_confirmed
            release.set()
            assert daemon_task is not None
            await daemon_task
            if not stop_first:
                original = docker.resources[old.records[request.ref.id].name]
                observation = await replacement.ensure_ready(request)
                assert observation.container_id == original.id
                runner.launch.assert_awaited_once_with(
                    replacement.executions[request.ref.id], original.id
                )
            removed = await replacement.remove(request.ref, TerminationReason.REQUESTED)
            assert removed.removal_confirmed and docker.creates == 1
            assert len(docker.deleted_ids) == 1 and not docker.resources
        finally:
            release.set()
            await replacement.close()

    asyncio.run(exercise())


def test_lost_prestart_delete_ack_is_reconciled_before_new_create(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        old, request, docker, clock, guard = await setup(tmp_path, is_job=True)
        old.jobs = AsyncMock(spec=JobRunner)
        activity = old.executions[request.ref.id].activity
        assert activity is not None
        await activity
        original = old.records[request.ref.id].container_id
        assert original is not None
        delete = docker.delete

        async def lose_ack(identifier: str) -> None:
            await delete(identifier)
            raise OSError("Docker delete acknowledgement lost")

        monkeypatch.setattr(docker, "delete", lose_ack)
        await old.close()
        assert old.records[request.ref.id].discarding_container and not docker.resources
        monkeypatch.setattr(docker, "delete", delete)
        replacement = Supervisor(
            old.config,
            docker,
            old.artifact_path,
            guard,
            clock,
            clock.monotonic,
            jobs=AsyncMock(spec=JobRunner),
        )
        await replacement.start()
        try:
            observation = await replacement.ensure_ready(request)
            assert observation.container_id is not None and observation.container_id != original
            assert not replacement.records[request.ref.id].discarding_container
            assert docker.creates == 2 and docker.deleted_ids == [original]
        finally:
            await replacement.close()

    asyncio.run(exercise())


async def left_running(
    root: Path, *, running: bool, **changes: Any
) -> tuple[Supervisor, EnsureRequest, Daemon, Clock, AsyncMock]:
    """Return the replacement for a supervisor that stopped after starting a job."""
    old, request, docker, clock, guard = await setup(root, is_job=True, **changes)
    old.jobs = AsyncMock(spec=JobRunner)
    activity = old.executions[request.ref.id].activity
    assert activity is not None
    await activity
    record = old.records[request.ref.id]
    record.start_uncertain = True
    old.journal.save()
    await old.close()
    docker.resources[record.name] = docker.resources[record.name].model_copy(
        update={"running": running, "started": True}
    )
    runner = AsyncMock(spec=JobRunner)
    runner.receipts = AsyncMock()
    runner.receipts.adopt.return_value = True
    replacement = Supervisor(
        old.config, docker, old.artifact_path, guard, clock, clock.monotonic, jobs=runner
    )
    return replacement, request, docker, clock, runner


def test_a_journal_fault_during_recovery_still_collects_the_running_job(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise() -> None:
        replacement, request, docker, _, runner = await left_running(tmp_path, running=True)
        save = replacement.journal.save
        faults = [OSError("journal write failed")]

        def fail_once() -> None:
            if faults:
                raise faults.pop()
            save()

        monkeypatch.setattr(replacement.journal, "save", fail_once)
        await replacement.start()
        try:
            await replacement.recover(request.ref.id)
            await replacement.ensure_ready(request)
            runner.collect.assert_called_once()
            assert not docker.deleted_ids and not faults
        finally:
            await replacement.close()

    asyncio.run(exercise())


@pytest.mark.parametrize("dependency", ["postgres", "docker"])
@pytest.mark.parametrize("running", [False, True], ids=["finished", "running"])
def test_an_outage_at_startup_keeps_a_finished_job_past_its_deadline(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, dependency: str, running: bool
) -> None:
    async def exercise() -> None:
        replacement, request, docker, clock, runner = await left_running(tmp_path, running=running)
        clock.advance_wall(3601)
        inspect = docker.inspect
        if dependency == "postgres":
            runner.receipts.adopt.side_effect = OSError("database unavailable")
        else:
            monkeypatch.setattr(docker, "inspect", AsyncMock(side_effect=OSError("no daemon")))
        await replacement.start()
        try:
            if dependency == "postgres":
                runner.receipts.adopt.side_effect = None
            else:
                monkeypatch.setattr(docker, "inspect", inspect)
            assert await replacement.recover(request.ref.id) is not running
            assert bool(docker.deleted_ids) is running
            assert runner.collect.called is not running
        finally:
            await replacement.close()

    asyncio.run(exercise())


def test_an_expired_workflow_waits_for_the_result_of_a_finished_job(tmp_path: Path) -> None:
    async def exercise() -> None:
        replacement, request, _, clock, runner = await left_running(tmp_path, running=False)
        clock.advance_wall(3601)
        finished = asyncio.Event()

        async def publish() -> None:
            await finished.wait()

        def collect(execution: SandboxExecution, _: str) -> None:
            execution.job_task = asyncio.create_task(publish())

        runner.collect.side_effect = collect
        repository = AsyncMock()
        repository.load_request.return_value = SimpleNamespace(
            sandbox_id=request.ref.id, principal=request.principal, spec=request.spec
        )
        activities = LifecycleActivities(repository, replacement)
        expired = StopRequest(sandbox_id=str(request.ref.id), reason="expired")
        await replacement.start()
        try:
            for _ in range(2):
                with pytest.raises(ApplicationError, match="result pending"):
                    await activities.request_stop(expired)
            repository.terminate.assert_not_awaited()
            runner.collect.assert_called_once()
            finished.set()
            await asyncio.sleep(0)
            await activities.request_stop(expired)
            repository.terminate.assert_awaited_once()
        finally:
            await replacement.close()

    asyncio.run(exercise())


def test_an_expired_workflow_stops_waiting_for_an_unreadable_result(tmp_path: Path) -> None:
    async def exercise() -> None:
        replacement, request, _, clock, runner = await left_running(tmp_path, running=False)
        runner.collect.side_effect = lambda execution, _: setattr(
            execution, "job_task", asyncio.create_task(asyncio.Event().wait())
        )
        await replacement.start()
        try:
            assert replacement.collecting(request.ref.id)
            clock.advance(3601)
            assert not replacement.collecting(request.ref.id)
        finally:
            await replacement.close()

    asyncio.run(exercise())


def test_a_job_stopped_during_adoption_is_not_collected(tmp_path: Path) -> None:
    async def exercise() -> None:
        replacement, request, docker, _, runner = await left_running(tmp_path, running=True)

        async def expire(*_: object) -> bool:
            await replacement.remove(request.ref, TerminationReason.EXPIRED)
            return True

        runner.receipts.adopt.side_effect = expire
        await replacement.start()
        try:
            runner.receipts.adopt.assert_awaited_once()
            runner.collect.assert_not_called()
            assert not docker.resources
        finally:
            await replacement.close()

    asyncio.run(exercise())


def test_a_stalled_database_cannot_block_startup(tmp_path: Path) -> None:
    async def exercise() -> None:
        replacement, request, docker, _, runner = await left_running(
            tmp_path, running=True, docker_timeout=0.05
        )

        async def stall(*_: object) -> None:
            await asyncio.Event().wait()

        runner.receipts.adopt.side_effect = stall
        async with asyncio.timeout(5):
            await replacement.start()
        try:
            assert docker.resources
            runner.receipts.adopt.side_effect = None
            assert await replacement.recover(request.ref.id)
        finally:
            await replacement.close()

    asyncio.run(exercise())
