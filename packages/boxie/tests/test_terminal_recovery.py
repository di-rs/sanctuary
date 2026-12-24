"""An open terminal outlives its supervisor, and the next one rejoins it."""

import asyncio
import struct
from collections.abc import Awaitable, Callable
from pathlib import Path

import pytest
from boxie.domain.errors import BoxieError
from boxie.domain.lifecycle import EnsureRequest
from boxie.domain.models import Principal, SandboxState, TerminationReason
from boxie.sandbox.execution.supervisor import Supervisor
from boxie.sandbox.terminal.holder import STATE, HeldTerminal
from boxie_test_support.execution import Daemon, Guard
from boxie_test_support.supervisor import Clock
from lifecycle_support import settled, setup

OWNER = Principal("one")


async def left_open(
    root: Path,
) -> tuple[Supervisor, Supervisor, EnsureRequest, Daemon, Clock, Guard]:
    old, request, daemon, clock, guard = await setup(root)
    await settled(old, request.ref, SandboxState.READY)
    epoch = await old.attach(request.ref, attachment_order=1)
    await old.resize(request.ref, epoch, 100, 30)
    stream = next(iter(daemon.streams.values()))
    stream.queue.put_nowait(b"before")
    replay = old.executions[request.ref.id].pty.replay
    while not replay.tail:
        await asyncio.sleep(0.001)
    await old.close()
    assert not replay.closed, "a closing supervisor must not report that the terminal ended"
    replacement = Supervisor(old.config, daemon, old.artifact_path, guard, clock, clock.monotonic)
    return old, replacement, request, daemon, clock, guard


def run(root: Path, exercise: Callable[..., Awaitable[None]]) -> None:
    async def body() -> None:
        old, replacement, *rest = await left_open(root)
        try:
            await exercise(old, replacement, *rest)
        finally:
            await replacement.close()

    asyncio.run(body())


def test_replacement_rejoins_with_retained_output_and_new_attachment(tmp_path: Path) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        identifier = request.ref.id
        assert not daemon.deleted_ids
        with pytest.raises(BoxieError) as pending:
            replacement.terminal_ref(OWNER, identifier)
        assert pending.value.status == 503
        await replacement.start()
        assert replacement.terminal_ref(OWNER, identifier) == request.ref
        replay = replacement.executions[identifier].pty.replay
        frame = replay.after(0)[0]
        assert (frame.sequence, frame.data, frame.geometry) == (1, b"before", (100, 30))
        assert replay.geometry == (100, 30)
        assert (await replacement.inspect(request.ref)).state == SandboxState.READY
        with pytest.raises(BoxieError):
            await replacement.write(request.ref, 1, b"stale", source="user")
        epoch = await replacement.attach(request.ref, attachment_order=2, resume_after=1)
        await replacement.write(request.ref, epoch, b"after", source="user")
        while replay.tail < 2:
            await asyncio.sleep(0.001)
        assert replay.after(1)[0].data == b"after"
        assert daemon.creates == len(daemon.started) == 1 and not daemon.deleted_ids

    run(tmp_path, exercise)


@pytest.mark.parametrize(
    ("fate", "reason"),
    [
        ("exited", TerminationReason.EXITED),
        ("missing", TerminationReason.SUPERVISOR_RESTART),
        ("stopped", TerminationReason.SUPERVISOR_RESTART),
        ("expired", TerminationReason.EXPIRED),
    ],
)
def test_replacement_ends_a_terminal_it_cannot_rejoin(
    tmp_path: Path, fate: str, reason: TerminationReason
) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        if fate == "exited":
            daemon.exit(next(iter(daemon.streams)))
        elif fate == "missing":
            daemon.resources.clear()
        elif fate == "stopped":
            guard.stopped = True
        else:
            clock.advance(3600)
        await replacement.start()
        ended = await replacement.inspect(request.ref)
        assert ended.reason == reason and ended.removal_confirmed
        assert not daemon.resources and daemon.creates == 1

    run(tmp_path, exercise)


def test_outage_grants_a_full_reconnect_grace_but_not_a_longer_lifetime(tmp_path: Path) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        policy = request.spec.policy
        clock.advance(policy.idle_seconds + 1)
        await replacement.start()
        timers = replacement.executions[request.ref.id].timers
        assert timers.disconnect == clock.monotonic() + policy.disconnect_seconds
        assert timers.idle == clock.monotonic() + policy.disconnect_seconds
        assert timers.absolute == policy.max_seconds
        clock.advance(policy.disconnect_seconds / 2)
        await replacement.renew_control_lease(request.ref, replacement.boot_id)
        clock.advance(policy.disconnect_seconds / 2)
        ended = await settled(replacement, request.ref, SandboxState.TERMINATED)
        assert ended.reason in (TerminationReason.IDLE, TerminationReason.DISCONNECTED)

    run(tmp_path, exercise)


def test_slow_recovery_does_not_use_up_the_reconnect_grace(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        policy = request.spec.policy
        clock.advance(policy.idle_seconds + 1)

        async def slow(*_: object) -> bool:
            clock.advance(40)
            return True

        monkeypatch.setattr(guard, "adopt_terminal", slow)
        await replacement.start()
        timers = replacement.executions[request.ref.id].timers
        assert timers.idle == timers.disconnect == clock.monotonic() + policy.disconnect_seconds

    run(tmp_path, exercise)


def test_failed_rejoin_leaves_the_sandbox_running_for_a_retry(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        async def unavailable(*_: object) -> bool:
            raise OSError("database unavailable")

        with monkeypatch.context() as patch:
            patch.setattr(guard, "adopt_terminal", unavailable)
            await replacement.start()
        assert not daemon.deleted_ids
        assert await replacement.recover(request.ref.id)
        assert replacement.executions[request.ref.id].pty.replay.tail == 1

    run(tmp_path, exercise)


def test_output_from_the_outage_is_replayed(tmp_path: Path) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        next(iter(daemon.streams.values())).queue.put_nowait(b"unattended")
        await replacement.start()
        replay = replacement.executions[request.ref.id].pty.replay
        async with asyncio.timeout(2):
            while replay.tail < 2:
                await asyncio.sleep(0.001)
        assert [frame.data for frame in replay.after(1)] == [b"unattended"]

    run(tmp_path, exercise)


def test_failed_rejoin_does_not_start_the_reconnect_grace(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        async def unavailable(*_: object) -> bool:
            raise OSError("database unavailable")

        with monkeypatch.context() as patch:
            patch.setattr(guard, "adopt_terminal", unavailable)
            await replacement.start()
        timers = replacement.executions[request.ref.id].timers
        assert timers.idle is None and timers.disconnect is None
        clock.advance(89)
        assert await replacement.recover(request.ref.id)
        assert timers.disconnect == clock.monotonic() + request.spec.policy.disconnect_seconds

    run(tmp_path, exercise)


def test_shell_exit_during_the_takeover_removes_the_sandbox_at_once(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        deleting = asyncio.Event()
        delete = daemon.delete

        async def slow_delete(identifier: str) -> None:
            deleting.set()
            await asyncio.sleep(0.02)
            await delete(identifier)

        async def adopt(*_: object) -> bool:
            daemon.exit(next(iter(daemon.streams)))
            await deleting.wait()
            return True

        monkeypatch.setattr(daemon, "delete", slow_delete)
        monkeypatch.setattr(guard, "adopt_terminal", adopt)
        await replacement.start()
        ended = await settled(replacement, request.ref, SandboxState.TERMINATED)
        assert ended.reason == TerminationReason.EXITED and ended.removal_confirmed
        assert clock.monotonic() == 0 and not daemon.resources

    run(tmp_path, exercise)


def test_unwritable_journal_keeps_the_terminal_only_for_its_lease(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    async def exercise(
        old: Supervisor,
        replacement: Supervisor,
        request: EnsureRequest,
        daemon: Daemon,
        clock: Clock,
        guard: Guard,
    ) -> None:
        def read_only(*_: object) -> None:
            raise OSError("read-only journal")

        with monkeypatch.context() as patch:
            patch.setattr(replacement.journal, "save", read_only)
            await replacement.start()
            assert not daemon.deleted_ids
            clock.advance(91)
            async with asyncio.timeout(2):
                while daemon.resources:
                    await asyncio.sleep(0.001)
        ended = await settled(replacement, request.ref, SandboxState.TERMINATED)
        assert ended.reason == TerminationReason.CONTROL_PLANE_LOST

    run(tmp_path, exercise)


def test_retried_start_keeps_one_reader(tmp_path: Path) -> None:
    async def exercise() -> None:
        supervisor, request, _, _, _ = await setup(tmp_path)
        try:
            await settled(supervisor, request.ref, SandboxState.READY)
            terminal = supervisor.executions[request.ref.id].pty
            reader = terminal.reader
            await terminal.start()
            assert terminal.reader is reader
        finally:
            await supervisor.close()

    asyncio.run(exercise())


def test_dropped_docker_attachment_reconnects_without_losing_output(tmp_path: Path) -> None:
    async def exercise() -> None:
        supervisor, request, daemon, _, _ = await setup(tmp_path)
        try:
            await settled(supervisor, request.ref, SandboxState.READY)
            stream = next(iter(daemon.streams.values()))
            replay = supervisor.executions[request.ref.id].pty.replay
            stream.queue.put_nowait(b"one")
            stream.queue.put_nowait(b"")
            stream.queue.put_nowait(b"two")
            async with asyncio.timeout(2):
                while replay.tail < 2:
                    await asyncio.sleep(0.001)
            assert [frame.data for frame in replay.after(0)] == [b"one", b"two"]
            assert not daemon.deleted_ids
        finally:
            await supervisor.close()

    asyncio.run(exercise())


class Pipe:
    def __init__(self, *chunks: bytes) -> None:
        self.chunks, self.written = list(chunks), b""

    async def read(self) -> bytes:
        return self.chunks.pop(0) if self.chunks else b""

    async def write(self, data: bytes) -> None:
        self.written += data
        if data.startswith(b"\nS "):
            nonce = data.split()[1]
            state = nonce + STATE.pack(7, 90, 20)
            self.chunks = [b"old bytes", state[:5], state[5:], *self.chunks]

    async def close(self) -> None:
        pass


class EndedPipe(Pipe):
    async def write(self, data: bytes) -> None:
        pass


def frame(kind: int, payload: bytes) -> bytes:
    return struct.pack(">BI", kind, len(payload)) + payload


def test_holder_protocol_survives_split_reads_and_rejects_malformed_frames() -> None:
    async def exercise() -> None:
        output = frame(1, struct.pack(">QQHH", 8, 5, 90, 20) + b"hello")
        pipe = Pipe(output[:3], output[3:20], output[20:])
        held = HeldTerminal(pipe)
        assert await held.sync(6) == (7, (90, 20))
        received = await held.read()
        assert received is not None
        assert (received.sequence, received.end, received.data) == (8, 5, b"hello")
        assert await held.read() is None
        await held.write(b"a\n.")
        assert pipe.written.endswith(b"I 610a2e.\n")
        for bad in (
            frame(3, b"xx"),
            frame(4, b"x"),
            frame(1, b"short"),
            struct.pack(">BI", 1, 1 << 30),
        ):
            with pytest.raises(ValueError, match="invalid terminal frame"):
                await HeldTerminal(Pipe(bad)).read()
        with pytest.raises(ConnectionError):
            await HeldTerminal(EndedPipe(b"unrelated bytes")).sync(0)

    asyncio.run(exercise())


class Acknowledging(Pipe):
    def __init__(self) -> None:
        super().__init__()
        self.arrived: asyncio.Queue[bytes] = asyncio.Queue()

    async def read(self) -> bytes:
        return await self.arrived.get()


def test_resize_waits_for_its_own_reply_and_ends_with_its_attachment() -> None:
    async def exercise() -> None:
        pipe = Acknowledging()
        held = HeldTerminal(pipe)
        reader = asyncio.create_task(held.read())
        lost = asyncio.create_task(held.resize(90, 20))
        await asyncio.sleep(0)
        lost.cancel()
        resized = asyncio.create_task(held.resize(100, 30))
        await asyncio.sleep(0)
        token = int(pipe.written.split()[-1].rstrip(b"."))
        # Another supervisor's attachment and resize are answered on the same output.
        pipe.arrived.put_nowait(frame(3, b"f" * 32 + STATE.pack(7, 90, 20)))
        pipe.arrived.put_nowait(frame(2, STATE.pack(token ^ 1, 91, 21)))
        await asyncio.sleep(0.01)
        assert not resized.done() and not reader.done()
        pipe.arrived.put_nowait(frame(2, STATE.pack(token, 100, 30)))
        await resized
        cut = asyncio.create_task(held.resize(110, 40))
        await asyncio.sleep(0)
        await held.close()
        with pytest.raises(ConnectionError):
            await cut
        pipe.arrived.put_nowait(b"")
        assert await reader is None

    asyncio.run(exercise())
