"""One task per unfinished sandbox, driven by what PostgreSQL says about it."""

import asyncio
import logging
import time
from collections.abc import AsyncIterator, Awaitable, Callable
from contextlib import asynccontextmanager
from contextvars import Context
from datetime import timedelta
from uuid import UUID, uuid4

from boxie.dispatch.operations import (
    CleanupPending,
    LifecycleFacts,
    LifecycleOperations,
    ProvisioningStopped,
)
from boxie.domain.errors import BoxieError
from boxie.domain.models import TerminationReason
from boxie.observability.events import Transition, deliver, emit
from boxie.observability.telemetry.context import bind_context, request_context
from boxie.persistence.outbox import PostgresOutbox

logger = logging.getLogger(__name__)

SCAN_SECONDS = 5
READY_SECONDS = 30
INSPECT_SECONDS = 30
RETRY_SECONDS = 10
SHUTDOWN_SECONDS = 25
# A hung step must leave room for another lease renewal within the 90 second lease.
STEP_SECONDS = 20
# Starting a container holds a SQL connection, so starts must not take the whole pool.
CONCURRENT_PROVISIONS = 8
TERMINAL_PROVISION_SECONDS = 120
TERMINAL_PROVISION_ATTEMPTS = 5

type Origin = Callable[[UUID, str], Awaitable[str | None]]
type Listen = Callable[[], AsyncIterator[None]]


class _Failed(Exception):
    def __init__(self, permanent: bool) -> None:
        super().__init__("lifecycle operation failed")
        self.permanent = permanent


class _Closing(Exception):
    """The supervisor is shutting down between two steps."""


def _category(error: Exception) -> tuple[str, bool]:
    if isinstance(error, ProvisioningStopped):
        return "ProvisioningStopped", True
    if isinstance(error, CleanupPending):
        return "CleanupPending", False
    if isinstance(error, BoxieError) and error.status in {400, 404, 422}:
        return "InvalidRequest", True
    return "DependencyUnavailable", False


class SandboxDriver:
    def __init__(self, owner: Dispatcher, sandbox_id: UUID) -> None:
        self.owner, self.sandbox_id = owner, sandbox_id
        self.changed = asyncio.Event()
        self.step_ids: dict[str, str] = {}

    async def _attempt[T](
        self, name: str, operation: Callable[[], Awaitable[T]], attempt: int, seconds: float
    ) -> T:
        if self.owner.closing.is_set():
            raise _Closing
        if name in ("facts", "inspect", "expire"):
            origin: str | None = self.step_ids.setdefault(name, str(uuid4()))
        else:
            origin = await self.owner.origin_of(self.sandbox_id, name)
        with (
            request_context(origin),
            bind_context(sandbox_id=str(self.sandbox_id), attempt=attempt),
        ):
            try:
                async with asyncio.timeout(seconds):
                    result = await operation()
            except Exception as error:
                category, permanent = _category(error)
                deliver(
                    emit, Transition(event="operation.failed", reason=category, outcome="failed")
                )
                raise _Failed(permanent) from None
        self.step_ids.pop(name, None)
        return result

    async def _pause(self, attempt: int) -> None:
        try:
            async with asyncio.timeout(min(2 ** (attempt - 1), RETRY_SECONDS)):
                await self.owner.closing.wait()
        except TimeoutError:
            return
        raise _Closing

    async def _persist[T](
        self, name: str, operation: Callable[[], Awaitable[T]], seconds: float | None = None
    ) -> T:
        """An accepted sandbox stays owned, however long its database or Docker is away."""
        attempt = 1
        while True:
            try:
                return await self._attempt(name, operation, attempt, seconds or STEP_SECONDS)
            except _Failed:
                await self._pause(min(attempt, 8))
            attempt += 1

    async def _provision(self, facts: LifecycleFacts) -> bool:
        operations = self.owner.operations
        budget: float = TERMINAL_PROVISION_SECONDS
        if facts.is_job:
            # A job keeps its admitted deadline. Every attempt still needs the
            # one-time SQL authorization to start.
            remaining = facts.absolute_deadline - operations.supervisor.clock()
            budget = max(30, remaining.total_seconds())
        try:
            async with asyncio.timeout(budget):
                attempt = 1
                while True:
                    try:
                        async with self.owner.provisioning:
                            await self._attempt(
                                "ensure", lambda: operations.ensure(self.sandbox_id), attempt, 30
                            )
                        return True
                    except _Failed as error:
                        if error.permanent or (
                            not facts.is_job and attempt >= TERMINAL_PROVISION_ATTEMPTS
                        ):
                            return False
                    await self._pause(min(attempt, 8))
                    attempt += 1
        except TimeoutError:
            return False

    async def run(self) -> None:
        operations, identifier = self.owner.operations, self.sandbox_id
        provisioning: asyncio.Task[bool] | None = None
        reason = TerminationReason.REQUESTED
        next_inspection: float | None = None
        try:
            while True:
                self.changed.clear()  # Clear before reading, so a racing command is seen.
                facts = await self._persist("facts", lambda: operations.facts(identifier))
                if facts.cleaned:
                    return
                if facts.desired_stop:
                    break
                if next_inspection is None:
                    # A sandbox that outlived a supervisor needs its control lease back at once.
                    grace = 0 if facts.was_ready else INSPECT_SECONDS
                    next_inspection = self.owner.monotonic() + grace
                if provisioning is None and not facts.was_ready:
                    provisioning = asyncio.create_task(self._provision(facts))
                    provisioning.add_done_callback(lambda _task: self.changed.set())
                if provisioning is not None and provisioning.done() and not provisioning.result():
                    reason = TerminationReason.PROVISIONING_FAILED
                    break
                if self.owner.monotonic() >= next_inspection:
                    next_inspection = self.owner.monotonic() + INSPECT_SECONDS
                    try:
                        await self._attempt(
                            "inspect",
                            lambda: operations.inspect_and_renew(identifier),
                            1,
                            STEP_SECONDS,
                        )
                    except _Failed:
                        next_inspection = self.owner.monotonic() + SCAN_SECONDS
                    continue
                remaining = facts.absolute_deadline - operations.supervisor.clock()
                delay = next_inspection - self.owner.monotonic()
                if remaining <= timedelta():
                    try:
                        await self._attempt(
                            "expire",
                            lambda: operations.request_stop(identifier, TerminationReason.EXPIRED),
                            1,
                            STEP_SECONDS,
                        )
                        continue
                    except _Failed:
                        delay = min(delay, 1)
                else:
                    delay = min(delay, remaining.total_seconds())
                await self._wait(max(0.1, delay))
        finally:
            if provisioning is not None:
                if not self.owner.closing.is_set():
                    provisioning.cancel()
                await asyncio.gather(provisioning, return_exceptions=True)
        # Deletion starts only after the stop is committed, and repeats until it is proven.
        await self._persist(
            "provisioning_failed" if reason == TerminationReason.PROVISIONING_FAILED else "stop",
            lambda: operations.request_stop(identifier, reason),
        )
        await self._persist(
            "remove", lambda: operations.remove(identifier), self.owner.removal_seconds
        )

    async def _wait(self, seconds: float) -> None:
        closing = asyncio.create_task(self.owner.closing.wait())
        changed = asyncio.create_task(self.changed.wait())
        try:
            await asyncio.wait(
                (closing, changed), timeout=seconds, return_when=asyncio.FIRST_COMPLETED
            )
        finally:
            closing.cancel()
            changed.cancel()
        if self.owner.closing.is_set():
            raise _Closing


class Dispatcher:
    def __init__(
        self,
        store: PostgresOutbox,
        operations: LifecycleOperations,
        *,
        listen: Listen | None = None,
        origin: Origin | None = None,
        monotonic: Callable[[], float] = time.monotonic,
    ) -> None:
        self.store, self.operations = store, operations
        self.listen, self.origin, self.monotonic = listen, origin, monotonic
        self.removal_seconds = 20 + 2 * operations.supervisor.config.docker_timeout
        self.drivers: dict[UUID, tuple[SandboxDriver, asyncio.Task[None]]] = {}
        self.committed, self.closing = asyncio.Event(), asyncio.Event()
        self.provisioning = asyncio.Semaphore(CONCURRENT_PROVISIONS)
        self._scanned_at: float | None = None

    @property
    def ready(self) -> bool:
        return (
            not self.closing.is_set()
            and self._scanned_at is not None
            and self.monotonic() - self._scanned_at <= READY_SECONDS
        )

    async def origin_of(self, sandbox_id: UUID, name: str) -> str | None:
        if self.origin is None:
            return None
        try:
            async with asyncio.timeout(0.1):
                return await self.origin(sandbox_id, name)
        except Exception:
            return None

    def _drive(self, sandbox_id: UUID) -> SandboxDriver:
        current = self.drivers.get(sandbox_id)
        if current is not None:
            return current[0]
        driver = SandboxDriver(self, sandbox_id)
        task = asyncio.create_task(driver.run(), context=Context())
        self.drivers[sandbox_id] = driver, task

        def finished(task: asyncio.Task[None]) -> None:
            self.drivers.pop(sandbox_id, None)
            if task.cancelled() or isinstance(error := task.exception(), _Closing):
                return
            if error is not None:
                logger.error("sandbox driver failed; restart pending: %s", sandbox_id)

        task.add_done_callback(finished)
        return driver

    def wake(self, sandbox_id: UUID) -> None:
        if not self.closing.is_set():
            self._drive(sandbox_id).changed.set()

    async def scan(self) -> None:
        """Pick up new commands, and any unfinished sandbox that nothing is driving."""
        while True:
            events = await self.store.pending()
            for event in events:
                self.wake(event.sandbox_id)
            if not events:
                break
            await self.store.acknowledge(events)
        for sandbox_id in await self.store.unfinished():
            if not self.closing.is_set():
                self._drive(sandbox_id)
        self._scanned_at = self.monotonic()

    async def _scan_forever(self) -> None:
        available = True
        while True:
            self.committed.clear()
            try:
                async with asyncio.timeout(20):
                    await self.scan()
                available = True
            except Exception:
                if available:
                    logger.warning("command queue unavailable; retry pending")
                available = False
            try:
                async with asyncio.timeout(SCAN_SECONDS):
                    await self.committed.wait()
            except TimeoutError:
                pass

    async def _listen_forever(self, listen: Listen) -> None:
        available = True
        while True:
            try:
                async for _ in listen():
                    available = True
                    self.committed.set()
            except Exception:
                # The periodic scan finds every command without notifications.
                if available:
                    logger.warning("command notifications unavailable; retry pending")
                available = False
            await asyncio.sleep(SCAN_SECONDS)

    @asynccontextmanager
    async def running(self) -> AsyncIterator[None]:
        background = [asyncio.create_task(self._scan_forever())]
        if self.listen is not None:
            background.append(asyncio.create_task(self._listen_forever(self.listen)))
        try:
            yield
        finally:
            self.closing.set()
            for task in background:
                task.cancel()
            await asyncio.gather(*background, return_exceptions=True)
            await self._close_drivers()

    async def _close_drivers(self) -> None:
        # Let a step that already reached Docker or SQL finish. Idle drivers end at once.
        tasks = [task for _driver, task in self.drivers.values()]
        if tasks:
            _done, unfinished = await asyncio.wait(tasks, timeout=SHUTDOWN_SECONDS)
            for task in unfinished:
                task.cancel()
            await asyncio.gather(*tasks, return_exceptions=True)
