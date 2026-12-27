"""The per-sandbox loop: retries, deadlines, stops and shutdown, without SQL or Docker."""

import asyncio
from collections.abc import AsyncIterator, Callable
from datetime import UTC, datetime, timedelta
from types import SimpleNamespace
from typing import Any, cast
from uuid import UUID, uuid4

import pytest
from boxie.dispatch import dispatcher as module
from boxie.dispatch import maintenance
from boxie.dispatch.dispatcher import Dispatcher
from boxie.dispatch.maintenance import Maintenance
from boxie.dispatch.operations import (
    CleanupPending,
    LifecycleFacts,
    LifecycleOperations,
    ProvisioningStopped,
)
from boxie.domain.errors import BoxieError
from boxie.domain.models import TerminationReason
from boxie.persistence.outbox import OutboxEvent, PostgresOutbox


class Operations:
    def __init__(self, **facts: Any) -> None:
        self.current = LifecycleFacts(
            **{
                "absolute_deadline": datetime.now(UTC) + timedelta(hours=1),
                "desired_stop": False,
                "cleaned": False,
                "is_job": False,
                "was_ready": False,
                **facts,
            }
        )
        self.supervisor = SimpleNamespace(
            clock=lambda: datetime.now(UTC), config=SimpleNamespace(docker_timeout=1)
        )
        self.calls: list[str] = []
        self.reasons: list[TerminationReason] = []
        self.faults: dict[str, Callable[[int], Exception | None]] = {}
        self.gates: dict[str, asyncio.Event] = {}
        self.cancelled: list[str] = []

    def count(self, name: str) -> int:
        return self.calls.count(name)

    def change(self, **facts: Any) -> None:
        self.current = LifecycleFacts(**{**self.current.__dict__, **facts})

    async def _step(self, name: str) -> None:
        self.calls.append(name)
        if name in self.gates:
            try:
                await self.gates[name].wait()
            except asyncio.CancelledError:
                self.cancelled.append(name)
                raise
        error = self.faults.get(name, lambda _: None)(self.count(name))
        if error is not None:
            raise error

    async def facts(self, _: UUID) -> LifecycleFacts:
        await self._step("facts")
        return self.current

    async def ensure(self, _: UUID) -> None:
        await self._step("ensure")

    async def inspect_and_renew(self, _: UUID) -> None:
        await self._step("inspect")

    async def request_stop(self, _: UUID, reason: TerminationReason) -> None:
        await self._step("stop")
        self.reasons.append(reason)
        self.change(desired_stop=True)

    async def remove(self, _: UUID) -> None:
        assert self.current.desired_stop, "removal must follow the committed stop"
        await self._step("remove")
        self.change(cleaned=True)


class Store:
    def __init__(self) -> None:
        self.sandbox = uuid4()
        self.events: list[OutboxEvent] = []
        self.held = True
        self.others: list[UUID] = []
        self.fault: Exception | None = None

    async def pending(self, _: UUID | None = None) -> list[OutboxEvent]:
        if self.fault is not None:
            raise self.fault
        return list(self.events)

    async def acknowledge(self, events: list[OutboxEvent]) -> None:
        self.events = [event for event in self.events if event not in events]

    async def unfinished(self) -> list[UUID]:
        return [self.sandbox, *self.others] if self.held else []


def dispatcher(operations: Operations, store: Store, **options: Any) -> Dispatcher:
    return Dispatcher(cast(PostgresOutbox, store), cast(LifecycleOperations, operations), **options)


async def until(condition: Callable[[], bool]) -> None:
    async with asyncio.timeout(5):
        while not condition():
            await asyncio.sleep(0.005)


@pytest.fixture(autouse=True)
def quick(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(module, "RETRY_SECONDS", 0.01)
    monkeypatch.setattr(module, "SCAN_SECONDS", 0.05)


@pytest.mark.parametrize("ready", [False, True])
def test_an_unfinished_sandbox_is_driven_without_any_command(ready: bool) -> None:
    async def exercise() -> None:
        operations, store = Operations(was_ready=ready), Store()
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("inspect" if ready else "ensure") == 1)
            assert operations.count("ensure") == (0 if ready else 1)
            assert operations.count("inspect") == (1 if ready else 0)

    asyncio.run(exercise())


def test_a_stop_during_provisioning_cancels_it_before_removal() -> None:
    async def exercise() -> None:
        operations, store = Operations(), Store()
        operations.gates["ensure"] = asyncio.Event()
        subject = dispatcher(operations, store)
        async with subject.running():
            await until(lambda: operations.count("ensure") == 1)
            operations.change(desired_stop=True)
            store.events.append(OutboxEvent(id=uuid4(), sandbox_id=store.sandbox))
            subject.committed.set()
            await until(lambda: operations.current.cleaned)
            assert operations.cancelled == ["ensure"] and not store.events
            assert operations.reasons == [TerminationReason.REQUESTED]

    asyncio.run(exercise())


@pytest.mark.parametrize("job", [False, True])
def test_only_a_job_keeps_retrying_until_its_deadline(job: bool) -> None:
    async def exercise() -> None:
        operations, store = Operations(is_job=job), Store()
        operations.faults["ensure"] = lambda count: OSError("Docker") if count <= 20 else None
        async with dispatcher(operations, store).running():
            if job:
                await until(lambda: operations.count("ensure") == 21)
                await asyncio.sleep(0.05)
                assert operations.count("ensure") == 21 and not operations.reasons
            else:
                await until(lambda: operations.current.cleaned)
                assert operations.count("ensure") == 5
                assert operations.reasons == [TerminationReason.PROVISIONING_FAILED]

    asyncio.run(exercise())


@pytest.mark.parametrize(
    "error", [ProvisioningStopped("ended"), BoxieError(422, "snapshot"), BoxieError(404, "gone")]
)
def test_a_permanent_provisioning_error_is_not_retried(error: Exception) -> None:
    async def exercise() -> None:
        operations, store = Operations(is_job=True), Store()
        operations.faults["ensure"] = lambda _: error
        async with dispatcher(operations, store).running():
            await until(lambda: operations.current.cleaned)
            assert operations.count("ensure") == 1

    asyncio.run(exercise())


@pytest.mark.parametrize("step", ["stop", "remove"])
@pytest.mark.parametrize(
    "error", [CleanupPending("pending"), BoxieError(422, "invalid"), OSError("SQL")]
)
def test_cleanup_never_gives_up(step: str, error: Exception) -> None:
    async def exercise() -> None:
        operations, store = Operations(desired_stop=True), Store()
        operations.faults[step] = lambda count: error if count <= 50 else None
        async with dispatcher(operations, store).running():
            await until(lambda: operations.current.cleaned)
            assert operations.count(step) == 51 and not operations.count("ensure")

    asyncio.run(exercise())


def test_a_deadline_waits_for_a_job_result_and_keeps_its_lease() -> None:
    async def exercise() -> None:
        operations, store = (
            Operations(is_job=True, was_ready=True, absolute_deadline=datetime.now(UTC)),
            Store(),
        )
        operations.faults["stop"] = lambda count: CleanupPending("result") if count < 3 else None
        async with dispatcher(operations, store).running():
            await until(lambda: operations.current.cleaned)
            assert operations.count("inspect") == 1
            assert operations.reasons[0] == TerminationReason.EXPIRED

    asyncio.run(exercise())


def test_a_ready_sandbox_expires_when_its_deadline_arrives() -> None:
    async def exercise() -> None:
        operations, store = (
            Operations(was_ready=True, absolute_deadline=datetime.now(UTC) + timedelta(seconds=1)),
            Store(),
        )
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("facts") == 2)
            await asyncio.sleep(0.2)
            assert not operations.reasons
            await until(lambda: operations.current.cleaned)
            assert operations.reasons[0] == TerminationReason.EXPIRED

    asyncio.run(exercise())


@pytest.mark.parametrize("job", [False, True])
def test_provisioning_ends_with_its_budget(monkeypatch: pytest.MonkeyPatch, job: bool) -> None:
    monkeypatch.setattr(module, "TERMINAL_PROVISION_SECONDS", 0.1)

    async def exercise() -> None:
        operations, store = Operations(is_job=job), Store()
        operations.gates["ensure"] = asyncio.Event()
        async with dispatcher(operations, store).running():
            if job:
                await until(lambda: operations.count("ensure") == 1)
                await asyncio.sleep(0.3)
                assert not operations.reasons
                operations.gates["ensure"].set()
            else:
                await until(lambda: operations.current.cleaned)
                assert operations.cancelled == ["ensure"]
                assert operations.reasons == [TerminationReason.PROVISIONING_FAILED]

    asyncio.run(exercise())


@pytest.mark.parametrize("step", ["facts", "inspect"])
def test_a_hung_step_is_cancelled_and_repeated(monkeypatch: pytest.MonkeyPatch, step: str) -> None:
    monkeypatch.setattr(module, "STEP_SECONDS", 0.05)

    async def exercise() -> None:
        operations, store = Operations(was_ready=True), Store()
        operations.gates[step] = asyncio.Event()
        async with dispatcher(operations, store).running():
            await until(lambda: len(operations.cancelled) >= 2)
            operations.gates[step].set()
            operations.change(desired_stop=True)
            await until(lambda: operations.current.cleaned)
            assert set(operations.cancelled) == {step}

    asyncio.run(exercise())


def test_a_failed_renewal_does_not_wait_for_the_next_interval() -> None:
    async def exercise() -> None:
        operations, store = Operations(was_ready=True), Store()
        operations.faults["inspect"] = lambda count: OSError("SQL") if count == 1 else None
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("inspect") == 2)

    asyncio.run(exercise())


def test_a_burst_provisions_a_bounded_number_at_once() -> None:
    async def exercise() -> None:
        operations, store = Operations(), Store()
        store.others = [uuid4() for _ in range(11)]
        gate = operations.gates["ensure"] = asyncio.Event()
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("facts") >= 12)
            await asyncio.sleep(0.1)
            assert operations.count("ensure") == module.CONCURRENT_PROVISIONS
            gate.set()
            await until(lambda: operations.count("ensure") == 12)

    asyncio.run(exercise())


def test_the_control_lease_is_renewed_and_a_failed_renewal_retried(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(module, "INSPECT_SECONDS", 0.02)

    async def exercise() -> None:
        operations, store = Operations(was_ready=True), Store()
        operations.faults["inspect"] = lambda count: OSError("SQL") if count == 2 else None
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("inspect") >= 4)
            assert not operations.reasons

    asyncio.run(exercise())


@pytest.mark.parametrize("stuck", [False, True])
def test_shutdown_lets_a_started_step_finish(monkeypatch: pytest.MonkeyPatch, stuck: bool) -> None:
    monkeypatch.setattr(module, "SHUTDOWN_SECONDS", 0.2)

    async def exercise() -> None:
        operations, store = Operations(), Store()
        gate = operations.gates["ensure"] = asyncio.Event()
        subject = dispatcher(operations, store)
        async with subject.running():
            await until(lambda: subject.ready and operations.count("ensure") == 1)
            if not stuck:
                asyncio.get_running_loop().call_later(0.05, gate.set)
        assert operations.cancelled == (["ensure"] if stuck else [])
        assert not subject.drivers and not subject.ready
        assert not operations.reasons and not operations.current.cleaned

    asyncio.run(exercise())


def test_shutdown_interrupts_an_idle_wait() -> None:
    async def exercise() -> None:
        operations, store = Operations(was_ready=True), Store()
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("facts") == 2)
            await asyncio.sleep(0.02)

    async def bounded() -> None:
        async with asyncio.timeout(2):
            await exercise()

    asyncio.run(bounded())


def test_a_crashed_driver_is_restarted(monkeypatch: pytest.MonkeyPatch) -> None:
    async def exercise() -> None:
        operations, store = Operations(), Store()
        run, runs = module.SandboxDriver.run, 0

        async def crash_once(driver: module.SandboxDriver) -> None:
            nonlocal runs
            runs += 1
            if runs == 1:
                raise RuntimeError("bug")
            await run(driver)

        monkeypatch.setattr(module.SandboxDriver, "run", crash_once)
        async with dispatcher(operations, store).running():
            await until(lambda: operations.count("ensure") == 1)

    asyncio.run(exercise())


def test_readiness_follows_the_command_queue(caplog: pytest.LogCaptureFixture) -> None:
    async def exercise() -> None:
        now = 100.0
        operations, store = Operations(), Store()
        store.held = False
        store.fault = OSError("SQL")
        subject = dispatcher(operations, store, monotonic=lambda: now)
        async with subject.running():
            await asyncio.sleep(0.15)
            assert not subject.ready
            store.fault = None
            await until(lambda: subject.ready)
            store.fault = OSError("SQL")
            await asyncio.sleep(0.1)
            now += 31
            assert not subject.ready
        assert caplog.messages.count("command queue unavailable; retry pending") == 2

    asyncio.run(exercise())


def test_a_notification_starts_a_scan_and_a_lost_connection_is_replaced(
    monkeypatch: pytest.MonkeyPatch, caplog: pytest.LogCaptureFixture
) -> None:
    async def exercise() -> None:
        operations, store = Operations(), Store()
        store.held = False
        connections = 0
        committed = asyncio.Event()

        async def listen() -> AsyncIterator[None]:
            nonlocal connections
            connections += 1
            yield
            if connections == 1:
                raise OSError("connection lost")
            await committed.wait()
            yield

        subject = dispatcher(operations, store, listen=listen)
        async with subject.running():
            await until(lambda: connections == 2 and subject.ready)
            monkeypatch.setattr(module, "SCAN_SECONDS", 60)
            await asyncio.sleep(0.1)
            store.events.append(OutboxEvent(id=uuid4(), sandbox_id=store.sandbox))
            committed.set()
            await until(lambda: operations.count("ensure") == 1)
            assert caplog.messages == ["command notifications unavailable; retry pending"]

    asyncio.run(exercise())


def test_failed_maintenance_repeats_without_stopping_the_other(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(maintenance, "RETRY_SECONDS", 0.01)

    async def exercise() -> None:
        calls: list[str] = []

        class Subject(Maintenance):
            async def collect_artifacts(self) -> None:
                calls.append("artifacts")
                raise OSError("disk")

            async def purge_expired(self) -> None:
                calls.append("retention")

        task = asyncio.create_task(Subject(*cast(Any, (None, None, None))).run())
        await until(lambda: calls.count("artifacts") >= 3)
        assert calls.count("retention") == 1 and not task.done()
        task.cancel()
        await asyncio.gather(task, return_exceptions=True)

    asyncio.run(exercise())
