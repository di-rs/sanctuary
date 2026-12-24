"""Supervisor-side view of a sandbox's PTY, with bounded sequenced output."""

import asyncio
from collections.abc import Awaitable, Callable
from dataclasses import replace
from uuid import uuid4

from boxie.domain.lifecycle import SupervisorObservation
from boxie.domain.models import TerminationReason
from boxie.observability.telemetry.context import request_context
from boxie.sandbox.docker import TerminalPort
from boxie.sandbox.terminal.replay import ReplayBuffer

RETRY_SECONDS = 0.5


class ExecutionTerminal:
    """PTY byte owner; attachment/activity decisions belong to the supervisor."""

    def __init__(
        self,
        stream: TerminalPort,
        output_limit: int,
        terminate: Callable[[TerminationReason], Awaitable[SupervisorObservation]],
        attach: Callable[[], Awaitable[TerminalPort | None]],
        timeout: float,
    ) -> None:
        self.stream, self.output_limit, self.terminate = stream, output_limit, terminate
        self.attach, self.timeout = attach, timeout
        self.remaining = output_limit
        self.replay = ReplayBuffer()
        self.reader: asyncio.Task[None] | None = None

    async def start(self) -> None:
        """Returns once the output retained inside the sandbox is available here."""
        if self.reader is not None:
            return
        try:
            await self._start()
        except BaseException:
            if self.reader is not None:
                self.reader.cancel()
                await asyncio.gather(self.reader, return_exceptions=True)
                self.reader = None
            raise

    async def _start(self) -> None:
        async with asyncio.timeout(self.timeout):
            tail, geometry = await self.stream.sync(self.replay.tail)
            with request_context(str(uuid4())):
                self.reader = asyncio.create_task(self._read())
            while self.replay.tail < tail and not self.reader.done():
                self.replay.changed.clear()
                changed = asyncio.create_task(self.replay.changed.wait())
                try:
                    await asyncio.wait((self.reader, changed), return_when=asyncio.FIRST_COMPLETED)
                finally:
                    changed.cancel()
            self.replay.resize(*geometry)

    async def _drain(self) -> bool:
        """Returns whether output may continue after this attachment."""
        while (frame := await self.stream.read()) is not None:
            over = frame.end - self.output_limit
            if over < len(frame.data):
                kept = frame.data[: len(frame.data) - max(0, over)]
                self.replay.append(replace(frame, data=kept))
            self.remaining = max(0, -over)
            if self.remaining == 0:
                return False
        return True

    async def _reattach(self) -> bool:
        """Docker can drop an attachment while the sandbox keeps running."""
        while True:
            try:
                async with asyncio.timeout(self.timeout):
                    await self.stream.close()
                    stream = await self.attach()
                    if stream is None:
                        return False
                    try:
                        await stream.sync(self.replay.tail)
                    except BaseException:
                        await stream.close()
                        raise
                    self.stream = stream
                    return True
            except Exception:
                await asyncio.sleep(RETRY_SECONDS)

    async def _read(self) -> None:
        reason = TerminationReason.EXITED
        while True:
            try:
                if not await self._drain():
                    reason = TerminationReason.OUTPUT_LIMIT
                    break
            except Exception:
                await asyncio.sleep(RETRY_SECONDS)
            if not await self._reattach():
                break
        await self.terminate(reason)

    async def resize(self, cols: int, rows: int) -> None:
        await self.stream.resize(cols, rows)
        self.replay.resize(cols, rows)

    async def release(self) -> None:
        """Stop reading, and leave the sandbox running for another supervisor."""
        if self.reader and self.reader is not asyncio.current_task():
            self.reader.cancel()
            await asyncio.gather(self.reader, return_exceptions=True)
        await self.stream.close()

    async def close(self) -> None:
        try:
            await self.release()
        finally:
            self.replay.close()
