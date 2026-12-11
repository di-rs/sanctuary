import hashlib
import json
import os
import stat
import subprocess
import time
from pathlib import Path
from unittest.mock import AsyncMock, Mock, patch
from uuid import UUID, uuid4

import pytest
from boxie.api.app import ApiConfig, create_app
from boxie.api.auth import ConsumerAuth
from boxie.domain.errors import BoxieError
from cli_playground.app import read_boxie_key
from fastapi.testclient import TestClient

from infra.control.bucket import Bucket
from infra.control.host import Host
from infra.control.keys import key_for, revoke
from infra.control.preview import changed_cli, eligible
from infra.control.release import Release
from infra.control.runtime import Site, install_service_secret, sql_role

SHA = "a" * 40
BLOB = "b" * 64


def test_service_secret_is_readable_only_by_its_owner_and_survives_reinstallation(
    tmp_path: Path,
) -> None:
    credential = tmp_path / "service/credential"
    install_service_secret(credential, os.getuid())
    first = credential.read_bytes()
    assert len(first.strip()) == 64
    credential.chmod(0o640)
    install_service_secret(credential, os.getuid())
    assert credential.read_bytes() == first
    assert credential.stat().st_uid == os.getuid()
    assert stat.S_IMODE(credential.stat().st_mode) == 0o400


def test_key_rotation_revocation_and_expiry_are_live(tmp_path: Path) -> None:
    directory, key = tmp_path / "records", tmp_path / "client/key"
    backend = ConsumerAuth({}, directory)
    key_for(directory, key, "pr-9", int(time.time()) + 60)
    first = read_boxie_key(key)
    assert backend.resolve("Bearer " + first).consumer_id == "pr-9"
    assert (directory / hashlib.sha256(first.encode()).hexdigest()).is_file()
    key_for(directory, key, "pr-9", None, rotate=True)
    assert not backend.accepts("Bearer " + first)
    second = read_boxie_key(key)
    assert second != first and backend.accepts("Bearer " + second)
    key_for(directory, key, "pr-9", 1)
    with pytest.raises(BoxieError):
        backend.resolve("Bearer " + second)
    key_for(directory, tmp_path / "persistent", "playground", None)
    revoke(directory, key, "pr-9")
    assert not key.exists()
    assert backend.accepts("Bearer " + read_boxie_key(tmp_path / "persistent"))


def test_release_schema_keeps_preview_bytes_out_of_the_host_config() -> None:
    release = Release("pr-42", SHA, {"bundle": BLOB}, 42)
    assert Release.decode(release.name, release.encode()) == release
    for changes in (
        {"name": "../postgres"},
        {"expires": True},
        {"expires": 0},
        {"blobs": {"boxie": BLOB}},
        {"commit": "main"},
        {"extra": "data"},
    ):
        with pytest.raises(ValueError):
            Release.decode(
                release.name, json.dumps(json.loads(release.encode()) | changes).encode()
            )
    for data in (b"[]", b"null", b"x" * 5000):
        with pytest.raises(ValueError):
            Release.decode("pr-42", data)
    assert sql_role("pr-42") != sql_role("playground")
    with pytest.raises(ValueError):
        sql_role("postgres")


def test_complete_cli_diff_and_non_cli_paths() -> None:
    roots = {"buildins/echo", "packages/kara"}
    for path in (
        "Cargo.lock",
        "utils/cli-schema/src/lib.rs",
        "buildins/echo/README.md",
        "packages/kara/tests/options.toml",
    ):
        assert changed_cli(["notes.md"] * 350 + [path], roots)
    assert not changed_cli(["infra/services/boxie.yml", "packages/boxie/src/x.py"], roots)
    assert not changed_cli([], roots)


@pytest.mark.parametrize(
    "state,draft,repo",
    [
        ("closed", False, "org/app"),
        ("open", True, "org/app"),
        ("open", False, "fork/app"),
        ("open", False, None),
    ],
)
def test_ineligible_pull_request_never_fetches_source(
    state: str, draft: bool, repo: str | None
) -> None:
    pr = {
        "state": state,
        "draft": draft,
        "head": {"sha": SHA, "repo": {"full_name": repo}},
        "base": {"sha": SHA, "ref": "master"},
    }
    with (
        patch("infra.control.preview.subprocess.check_output", return_value=json.dumps(pr)),
        patch("infra.control.preview.subprocess.run") as fetch,
    ):
        assert eligible("org/app", 42) == (False, SHA, SHA)
        fetch.assert_not_called()


def test_preview_activates_only_with_protected_gateway(tmp_path: Path) -> None:
    site = Mock(spec=Site)
    site.state = tmp_path
    prod = Release("playground", "c" * 40, {"bundle": BLOB, "playground": "d" * 64})
    site.applied.side_effect = lambda name: prod if name == "playground" else None
    host = Host(site, Mock(spec=Bucket))
    preview = Release("pr-42", SHA, {"bundle": BLOB}, int(time.time()) + 3600)
    with patch.object(host, "web") as web, patch.object(host, "load_images") as load:
        host.apply(preview)
    web.assert_called_once_with(preview, prod.commit)
    load.assert_not_called()
    assert Release.decode("pr-42", (tmp_path / "applied/pr-42.json").read_bytes()) == preview


def test_preview_retries_a_failed_gateway_upgrade(tmp_path: Path) -> None:
    site = Mock(spec=Site)
    site.state = tmp_path
    prod = Release("playground", "c" * 40, {"bundle": BLOB, "playground": "d" * 64})
    preview = Release("pr-42", SHA, {"bundle": BLOB}, int(time.time()) + 3600)
    site.applied.side_effect = lambda name: prod if name == "playground" else preview
    host = Host(site, Mock(spec=Bucket))
    instance = tmp_path / "instances/pr-42"
    instance.mkdir(parents=True)
    (instance / "version").write_text("e" * 40)
    (instance / "deployed-version").write_text("e" * 40)
    stamp = tmp_path / "applied/pr-42.json"
    stamp.parent.mkdir()
    stamp.write_bytes(preview.encode())
    with (
        patch.object(host, "client_key"),
        patch.object(host, "proxy"),
        patch.object(host, "gateway") as gateway,
        patch.object(host, "blob", return_value=tmp_path / "bundle"),
    ):
        site.compose.side_effect = subprocess.CalledProcessError(1, "migrate")
        with pytest.raises(subprocess.CalledProcessError):
            host.apply(preview)
        assert (instance / "version").read_text() == prod.commit
        assert not (instance / "deployed-version").exists()
        site.compose.side_effect = None
        host.apply(preview)
        assert [call.args[2] for call in gateway.call_args_list] == ["health", "upload"]
        assert (instance / "deployed-version").read_text() == prod.commit


def test_partial_retirement_revokes_before_attempting_proxy(tmp_path: Path) -> None:
    site = Mock(spec=Site)
    site.state = tmp_path
    host = Host(site, Mock(spec=Bucket))
    key = tmp_path / "instances/pr-2/client/key"
    key_for(tmp_path / "keys", key, "pr-2", None)
    auth = ConsumerAuth({}, tmp_path / "keys")
    bearer = "Bearer " + read_boxie_key(key)
    with (
        patch.object(host, "proxy", side_effect=RuntimeError("edge unavailable")),
        pytest.raises(RuntimeError),
    ):
        host.remove("pr-2")
    assert not auth.accepts(bearer)
    site.psql.assert_not_called()


def test_temporary_drain_key_keeps_authenticated_sandbox_owner(tmp_path: Path) -> None:
    directory = tmp_path / "keys"
    key = tmp_path / "instances/pr-2/client/key"
    key_for(directory, key, "pr-2", None)
    (key.parents[1] / "version").write_text(SHA)
    foreign = tmp_path / "foreign/key"
    key_for(directory, foreign, "pr-3", None)
    lifecycle = AsyncMock()
    lifecycle.terminate.side_effect = BoxieError(404, "sandbox not found")
    config = ApiConfig(release="test", consumers={}, consumer_key_directory=directory)

    def api(installation: UUID) -> TestClient:
        return TestClient(
            create_app(config, lifecycle, Mock(), Mock(), installation_id=installation)
        )

    sandbox = uuid4()
    request_id = str(uuid4())

    def missing(client: TestClient, token: str) -> str:
        response = client.delete(
            f"/v1/sandboxes/{sandbox}",
            headers={"Authorization": "Bearer " + token, "X-Request-ID": request_id},
        )
        assert response.status_code == 404 and response.json() == {"detail": "sandbox not found"}
        assert response.headers["X-Request-ID"] == request_id
        owner = response.headers.get("X-Boxie-Sandbox-Owner")
        assert isinstance(owner, str) and len(owner) == 64
        return owner

    site = Mock(spec=Site)
    site.state = tmp_path
    host = Host(site, Mock(spec=Bucket))
    original = read_boxie_key(key)
    with api(uuid4()) as client, api(uuid4()) as replacement:
        scope = missing(client, original)
        assert missing(replacement, original) != scope
        assert missing(client, read_boxie_key(foreign)) != scope

        def compose(*args: str) -> None:
            if "close" in args:
                drain = read_boxie_key(key)
                assert drain != original
                denied = client.delete(
                    f"/v1/sandboxes/{sandbox}", headers={"Authorization": "Bearer " + original}
                )
                assert denied.status_code == 401 and "X-Boxie-Sandbox-Owner" not in denied.headers
                assert missing(client, drain) == scope

        site.compose.side_effect = compose
        with patch.object(host, "proxy"), patch("infra.control.host.APP_UID", os.getuid()):
            host.remove("pr-2")
        assert any("close" in call.args for call in site.compose.call_args_list)
        site.psql.assert_called_once()
        assert not key.exists()


def test_sync_retries_failed_key_requests_and_keeps_successful_receipts(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SANCTUARY_STATE", str(tmp_path))
    for setting in ("PLAYGROUND_HOST", "PREVIEW_ZONE", "TEMPORAL_HOST", "GRAFANA_HOST"):
        monkeypatch.setenv(setting, "example.net")
    monkeypatch.setenv("SANCTUARY_R2_BUCKET", "releases")
    monkeypatch.setenv("CLOUDFLARE_ACCOUNT_ID", "a" * 32)
    site, bucket = Site(), Bucket()
    host = Host(site, bucket)
    records: dict[str, bytes] = {}
    (tmp_path / "applied").mkdir()
    for number in (1, 2, 3):
        name = f"pr-{number}"
        expires = 1 if number == 3 else int(time.time()) + 3600
        release = Release(name, SHA, {"bundle": BLOB}, expires)
        records[f"desired/{name}.json"] = release.encode()
        records[f"key-requests/{name}.json"] = b'{"action":"revoke","id":"1"}'
        if number != 3:
            (tmp_path / "applied" / f"{name}.json").write_bytes(release.encode())
    (tmp_path / "blobs").mkdir()
    cached = tmp_path / "blobs" / ("c" * 64)
    cached.write_bytes(b"partial release")
    records["key-requests/pr-1.json"] = b'{"id":"1"}'
    with (
        patch.object(
            bucket, "names", side_effect=lambda p: [k for k in records if k.startswith(p)]
        ),
        patch.object(
            bucket, "get", side_effect=lambda key, path, limit: path.write_bytes(records[key])
        ),
        patch.object(site, "network_setup"),
        patch("infra.control.host.subprocess.run"),
        patch.object(host, "apply"),
    ):
        with pytest.raises(RuntimeError, match="pr-1"):
            host.sync()
        assert not (tmp_path / "key-receipts/pr-1").exists()
        assert (tmp_path / "instances/pr-2/revoked").is_file()
        assert (tmp_path / "key-receipts/pr-2").read_bytes() == records["key-requests/pr-2.json"]
        assert not (tmp_path / "key-receipts/pr-3").exists()
        assert cached.is_file()
        records["key-requests/pr-1.json"] = b'{"action":"revoke","id":"2"}'
        with patch.object(host, "key_action", wraps=host.key_action) as action:
            host.sync()
        action.assert_called_once_with("pr-1", "revoke")
        assert (tmp_path / "instances/pr-1/revoked").is_file()
        assert (tmp_path / "key-receipts/pr-1").read_bytes() == records["key-requests/pr-1.json"]
        assert not cached.exists()


def test_key_rotation_waits_for_an_active_preview(tmp_path: Path) -> None:
    site, bucket = Mock(spec=Site), Mock(spec=Bucket)
    site.state = tmp_path
    expires = int(time.time()) + 3600
    site.applied.return_value = Release("pr-2", SHA, {"bundle": BLOB}, expires)
    request = b'{"action":"rotate","id":"1"}'
    bucket.read_record.return_value = request
    host = Host(site, bucket)
    marker = tmp_path / "instances/pr-2/retiring"
    marker.parent.mkdir(parents=True)
    marker.touch()
    receipt = tmp_path / "key-receipts/pr-2"
    with patch.object(host, "client_key") as client_key:
        host.apply_key_request("pr-2", "key-requests/pr-2.json")
        client_key.assert_not_called()
        assert not receipt.exists()
        with pytest.raises(ValueError, match="no active"):
            host.key_action("pr-2", "rotate")
        marker.unlink()
        host.apply_key_request("pr-2", "key-requests/pr-2.json")
        host.apply_key_request("pr-2", "key-requests/pr-2.json")
        client_key.assert_called_once_with("pr-2", expires, rotate=True)
        assert receipt.read_bytes() == request


def test_blob_integrity_failure_leaves_no_local_artifact(tmp_path: Path) -> None:
    (tmp_path / "blobs").mkdir()
    site, bucket = Mock(spec=Site), Mock(spec=Bucket)
    site.state = tmp_path
    bucket.get.side_effect = lambda _, destination, __: destination.write_bytes(b"different")
    with pytest.raises(ValueError, match="digest mismatch"):
        Host(site, bucket).blob(BLOB, 1024)
    assert not list((tmp_path / "blobs").iterdir())


def test_unprotected_config_is_rejected_before_extraction(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SANCTUARY_STATE", str(tmp_path))
    for key in ("PLAYGROUND_HOST", "PREVIEW_ZONE", "TEMPORAL_HOST", "GRAFANA_HOST"):
        monkeypatch.setenv(key, "example.net")
    site = Site()
    with patch(
        "infra.control.runtime.subprocess.run", side_effect=subprocess.CalledProcessError(1, "git")
    ) as git:
        with pytest.raises(subprocess.CalledProcessError):
            site.config(SHA)
    assert git.call_count == 1
    assert git.call_args.args[0] == ["git", "merge-base", "--is-ancestor", SHA, "origin/master"]
