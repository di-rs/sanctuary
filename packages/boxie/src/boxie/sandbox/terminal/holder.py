"""Speak to the PID 1 program that owns a sandbox's PTY, over a stream Docker may cut."""

import asyncio
import secrets
import struct
from typing import Protocol

from boxie.sandbox.terminal.replay import MAX_PAYLOAD, OutputFrame

OUTPUT, RESIZED = 1, 2
HEADER = struct.Struct(">BI")
OUTPUT_HEADER = struct.Struct(">QQHH")
SIZE = struct.Struct(">HH")
SYNCED = struct.Struct(">QHH")
INPUT_CHUNK = 4000


class ByteStream(Protocol):
    async def read(self) -> bytes: ...
    async def write(self, data: bytes) -> None: ...
    async def close(self) -> None: ...


class HeldTerminal:
    """One Docker attachment. The PTY and its retained output outlive it."""

    def __init__(self, stream: ByteStream) -> None:
        self.stream = stream
        self.pending = bytearray()
        self.resizes: list[asyncio.Future[None]] = []

    async def _fill(self) -> bool:
        data = await self.stream.read()
        self.pending.extend(data)
        return bool(data)

    async def _take(self, size: int) -> bytes | None:
        while len(self.pending) < size:
            if not await self._fill():
                return None
        data = bytes(self.pending[:size])
        del self.pending[:size]
        return data

    async def sync(self, cursor: int) -> tuple[int, tuple[int, int]]:
        """Request output after a sequence. Returns the last sequence and the current size."""
        nonce = secrets.token_hex(16).encode()
        # The newline ends any command that an earlier supervisor left unfinished.
        await self.stream.write(b"\nS %b %d.\n" % (nonce, cursor))
        while (found := self.pending.find(nonce)) < 0:
            del self.pending[: -len(nonce)]
            if not await self._fill():
                raise ConnectionError("terminal ended before it synchronized")
        del self.pending[: found + len(nonce)]
        state = await self._take(SYNCED.size)
        if state is None:
            raise ConnectionError("terminal ended before it synchronized")
        tail, columns, rows = SYNCED.unpack(state)
        return tail, (columns, rows)

    async def read(self) -> OutputFrame | None:
        while (header := await self._take(HEADER.size)) is not None:
            kind, size = HEADER.unpack(header)
            if not 0 < size <= OUTPUT_HEADER.size + MAX_PAYLOAD:
                raise ValueError("invalid terminal frame")
            payload = await self._take(size)
            if payload is None:
                break
            if kind == RESIZED and size == SIZE.size:
                if self.resizes and not (resized := self.resizes.pop(0)).done():
                    resized.set_result(None)
            elif kind == OUTPUT and size > OUTPUT_HEADER.size:
                sequence, end, columns, rows = OUTPUT_HEADER.unpack_from(payload)
                return OutputFrame(
                    sequence, payload[OUTPUT_HEADER.size :], (columns, rows), end=end
                )
            else:
                raise ValueError("invalid terminal frame")
        return None

    async def write(self, data: bytes) -> None:
        for offset in range(0, len(data), INPUT_CHUNK):
            await self.stream.write(b"I %b.\n" % data[offset : offset + INPUT_CHUNK].hex().encode())

    async def resize(self, columns: int, rows: int) -> None:
        """Returns once every later output frame carries the new size."""
        resized = asyncio.get_running_loop().create_future()
        self.resizes.append(resized)
        await self.stream.write(b"R %d %d.\n" % (columns, rows))
        await resized

    async def close(self) -> None:
        await self.stream.close()
