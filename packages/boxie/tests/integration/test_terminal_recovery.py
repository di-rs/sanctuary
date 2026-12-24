"""A browser rejoins the same shell after its supervisor stops or is killed."""

import asyncio
import json
import socket
from pathlib import Path

import httpx
import pytest
from boxie.persistence.migrate import migrate
from boxie_test_support.api import CONSUMER_AUTH, artifact, create, ready, serve, terminal_url
from boxie_test_support.dependencies import POSTGRES_IMAGE, docker
from boxie_test_support.native_terminal import Session
from boxie_test_support.supervisor import configuration
from websockets.asyncio.client import connect

from integration.test_job_recovery import job_api, supervisor_process

pytestmark = pytest.mark.integration

SHELL = "#!/bin/bash\nexec /bin/bash --noprofile --norc -i\n"


async def until(session: Session, expected: bytes) -> bytes:
    output = b""
    async with asyncio.timeout(20):
        while expected not in output:
            data = await session.read()
            assert data, output
            output += data
    return output


async def cleaned_up(client: httpx.AsyncClient, identifier: str) -> object:
    async with asyncio.timeout(20):
        while True:
            view = (await client.get(f"/v1/sandboxes/{identifier}")).json()
            if view["state"] == "terminated" and not view["cleanup_pending"]:
                return view["reason"]
            await asyncio.sleep(0.1)


@pytest.mark.parametrize("outage", ["graceful", "killed", "shell_exits"])
def test_open_terminal_outlives_its_supervisor(
    postgres_dsn: str, tmp_path: Path, outage: str
) -> None:
    migrate(postgres_dsn)
    config = configuration(tmp_path)
    counter = tmp_path / "counter"
    counter.mkdir()
    counter.chmod(0o777)
    shell = tmp_path / "shell.sh"
    shell.write_text(SHELL)
    shell.chmod(0o755)
    profiles = json.loads(config.profiles_file.read_bytes())
    profiles["default"]["image_digest"] = docker(
        "image", "inspect", "--format", "{{.Id}}", POSTGRES_IMAGE
    )
    config.profiles_file.write_text(json.dumps({"default": profiles["default"]}))
    owned = f"label=boxie.installation={config.identity.installation_id}"

    async def exercise(listener: socket.socket) -> None:
        async with (
            job_api(config, postgres_dsn, listener) as (app, env, _),
            serve(app) as url,
            httpx.AsyncClient(base_url=url, headers=CONSUMER_AUTH, timeout=20) as client,
        ):
            address = env.client.service_client.config.target_host
            async with supervisor_process(
                config, postgres_dsn, address, listener, tmp_path, None
            ) as original:
                identifier = await create(client, await artifact(client))
                async with asyncio.timeout(30):
                    while (await client.get(f"/v1/sandboxes/{identifier}")).json()["state"] in (
                        "accepted",
                        "provisioning",
                    ):
                        await asyncio.sleep(0.05)
                await ready(client, identifier)
                container = docker("ps", "-q", "--no-trunc", "--filter", owned)
                endpoint = terminal_url(client, identifier)
                async with connect(
                    endpoint, additional_headers=CONSUMER_AUTH, proxy=None
                ) as terminal:
                    session = Session(terminal.recv, terminal.send)
                    await session.start()
                    ending = "exit" if outage == "shell_exits" else "echo unat''tended"
                    await session.write(
                        b"kept=value; echo $$ > /evidence/effects; "
                        b"while [ ! -e /evidence/go ]; do sleep 0.1; done; "
                        + ending.encode()
                        + b"; echo wait''ing\n"
                    )
                    async with asyncio.timeout(20):
                        while not (counter / "effects").exists():
                            await asyncio.sleep(0.05)
                    await until(session, b"wait''ing\r\n")
                    seen = session.sequence
                    if outage == "graceful":
                        original.terminate()
                    else:
                        original.kill()
                    await asyncio.to_thread(original.join, 55)
                    assert original.exitcode is not None
            assert docker("ps", "-q", "--no-trunc", "--filter", owned) == container
            (counter / "go").touch()
            await asyncio.sleep(2)
            async with supervisor_process(config, postgres_dsn, address, listener, tmp_path, None):
                if outage == "shell_exits":
                    assert await cleaned_up(client, identifier) == "exited"
                    assert not docker("ps", "-aq", "--filter", owned)
                    return
                assert docker("ps", "-q", "--no-trunc", "--filter", owned) == container
                async with connect(
                    endpoint, additional_headers=CONSUMER_AUTH, proxy=None
                ) as terminal:
                    session = Session(terminal.recv, terminal.send)
                    await session.start(attachment_order=2, resume_after=seen)
                    replayed = await until(session, b"waiting\r\n")
                    assert b"unattended\r\n" in replayed and b"kept=value" not in replayed
                    await session.write(b"echo $kept-$$\n")
                    pid = (counter / "effects").read_bytes().strip()
                    await until(session, b"value-" + pid + b"\r\n")
                    await session.write(b"exit\n")
                    assert await cleaned_up(client, identifier) == "exited"
                assert not docker("ps", "-aq", "--filter", owned)

    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        try:
            asyncio.run(exercise(listener))
        finally:
            ids = docker("ps", "-aq", "--filter", owned).splitlines()
            if ids:
                docker("rm", "--force", *ids)
