"""Typed execution setup shared by lifecycle, retention and terminal tests."""

import asyncio
import json
from datetime import timedelta
from pathlib import Path
from typing import Any
from uuid import UUID, uuid4

from boxie.domain.lifecycle import EnsureRequest, SandboxRef, SupervisorObservation
from boxie.domain.models import Principal, SandboxSpec, SandboxState
from boxie.sandbox.execution.supervisor import Supervisor
from boxie_test_support.execution import Daemon, Guard, launch_execution
from boxie_test_support.supervisor import Clock, configuration


async def setup(
    root: Path, *, is_job: bool = False, limits: dict[str, int] | None = None, **changes: Any
) -> tuple[Supervisor, EnsureRequest, Daemon, Clock, Guard]:
    config = configuration(root, **changes)
    if limits is not None:
        profiles = json.loads(config.profiles_file.read_bytes())
        profiles["shell"]["limits"] = limits
        config.profiles_file.write_text(json.dumps(profiles))
    clock, daemon, guard = Clock(), Daemon(), Guard()

    async def artifact(principal: Principal, identifier: UUID) -> Path:
        return root

    supervisor = Supervisor(config, daemon, artifact, guard, clock, clock.monotonic)
    spec = SandboxSpec(uuid4(), "shell", ("/bin/sh",), {}, is_job=is_job)
    snapshot = supervisor.profiles.resolve_profile(spec.profile_id, spec.command, spec.env)
    request = EnsureRequest(
        SandboxRef(uuid4(), 1),
        Principal("one"),
        config.identity,
        spec,
        snapshot,
        clock(),
        clock() + timedelta(seconds=3600),
    )
    await launch_execution(supervisor, request)
    return supervisor, request, daemon, clock, guard


async def settled(
    supervisor: Supervisor, ref: SandboxRef, state: SandboxState
) -> SupervisorObservation:
    observation = None
    for _ in range(200):
        observation = await supervisor.inspect(ref)
        if observation.state == state:
            return observation
        await asyncio.sleep(0.001)
    raise AssertionError(observation)
