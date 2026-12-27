"""Request correlation is best effort and never decides a lifecycle step."""

import asyncio
from pathlib import Path
from typing import Any, cast
from uuid import uuid4

import pytest
from boxie.dispatch import dispatcher as dispatching
from boxie.dispatch.dispatcher import Dispatcher, SandboxDriver
from boxie.observability.origins import build_origin_lookup
from boxie.observability.telemetry.context import (
    current_context,
    current_request_id,
    request_context,
)
from boxie.persistence.database import SessionFactory


def driver(origin: Any) -> SandboxDriver:
    owner = cast(Any, Dispatcher).__new__(Dispatcher)
    owner.closing, owner.origin = asyncio.Event(), origin
    return SandboxDriver(owner, uuid4())


def test_a_slow_origin_lookup_does_not_delay_the_step() -> None:
    async def exercise() -> None:
        class Session:
            async def __aenter__(self) -> Any:
                assert current_request_id() is None
                await asyncio.sleep(10)

            async def __aexit__(self, *args: object) -> None:
                pass

        async def step() -> str | None:
            return current_request_id()

        subject = driver(build_origin_lookup(cast(SessionFactory, Session)))
        with request_context(str(uuid4())):
            async with asyncio.timeout(0.5):
                assert await subject._attempt("ensure", step, 1, 5) is None
            assert await subject._attempt("inspect", step, 1, 5) not in (
                None,
                current_request_id(),
            )

    asyncio.run(exercise())


def test_retries_of_a_periodic_step_share_an_id_that_the_next_one_does_not() -> None:
    async def exercise() -> None:
        seen: list[str | None] = []

        async def step() -> None:
            seen.append(current_request_id())
            if len(seen) < 3:
                raise OSError("SQL")

        subject = driver(None)
        for attempt in (1, 2):
            with pytest.raises(dispatching._Failed):
                await subject._attempt("facts", step, attempt, 5)
        await subject._attempt("facts", step, 3, 5)
        await subject._attempt("facts", step, 1, 5)
        assert len(set(seen[:3])) == 1 and seen[0] is not None
        assert seen[3] not in (None, seen[0])

    asyncio.run(exercise())


def test_a_failed_step_logs_its_origin_and_hides_its_error(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    async def exercise() -> None:
        creation, seen = str(uuid4()), []
        monkeypatch.setattr(
            dispatching, "emit", lambda event: seen.append((event.reason, current_context()))
        )

        async def origin(*_: object) -> str:
            return creation

        async def step() -> None:
            raise OSError("PRIVATE_SENTINEL")

        subject = driver(origin)
        with pytest.raises(dispatching._Failed) as failed:
            await subject._attempt("ensure", step, 3, 5)
        assert "PRIVATE_SENTINEL" not in str(failed.value) and failed.value.__cause__ is None
        assert seen == [
            (
                "DependencyUnavailable",
                {"request_id": creation, "sandbox_id": str(subject.sandbox_id), "attempt": 3},
            )
        ]

    asyncio.run(exercise())


@pytest.mark.integration
def test_steps_keep_the_request_that_caused_them(postgres_dsn: str, tmp_path: Path) -> None:
    from boxie.domain.models import TerminationReason
    from database_support import OWNER, database, upload

    async def exercise() -> None:
        creation, stop = str(uuid4()), str(uuid4())
        async with database(postgres_dsn, tmp_path) as (life, artifacts, sessions, _):
            with request_context(creation):
                view = await life.submit(OWNER, "step-origin", await upload(artifacts))
            lookup = build_origin_lookup(sessions)
            assert await lookup(view.id, "ensure") == creation
            assert await lookup(view.id, "provisioning_failed") == creation
            unrequested = await lookup(view.id, "stop")
            assert unrequested is not None and unrequested != creation
            assert await lookup(view.id, "stop") == unrequested
            with request_context(stop):
                await life.terminate(OWNER, view.id, TerminationReason.REQUESTED)
            assert await lookup(view.id, "ensure") == creation
            for step in ("provisioning_failed", "stop", "remove"):
                assert await lookup(view.id, step) == stop
            assert await lookup(uuid4(), "ensure") is None

    asyncio.run(exercise())
