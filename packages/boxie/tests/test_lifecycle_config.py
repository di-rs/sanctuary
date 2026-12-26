"""Supervisor configuration comes only from the operator's file."""

import json
from pathlib import Path
from uuid import uuid4

import pytest
from boxie.bootstrap.config import SupervisorConfig


def test_supervisor_file_ignores_environment_and_rejects_unknown_keys(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    config_path = tmp_path / "supervisor.json"
    data = {
        "data_dir": str(tmp_path / "approved"),
        "profiles_file": str(tmp_path / "profiles.json"),
        "credential_file": str(tmp_path / "credential"),
        "identity": {"installation_id": str(uuid4()), "host_id": "host-one"},
    }
    config_path.write_text(json.dumps(data))
    monkeypatch.setenv("DATA_DIR", str(tmp_path / "unapproved"))
    monkeypatch.setenv("BOXIE_DATA_DIR", str(tmp_path / "unapproved"))
    assert SupervisorConfig.from_file(config_path).data_dir == tmp_path / "approved"

    config_path.write_text(json.dumps({**data, "artifact_quota": {"consumer_objects": 2}}))
    monkeypatch.setenv("ARTIFACT_QUOTA", '{"consumer_objects": 2000}')
    assert SupervisorConfig.from_file(config_path).artifact_quota.consumer_objects == 2

    config_path.write_text(json.dumps({**data, "artifact_quota": {"consumer_bytes": 0}}))
    with pytest.raises(ValueError, match="consumer_bytes"):
        SupervisorConfig.from_file(config_path)

    config_path.write_text(json.dumps({**data, "secret-value": "secret-value"}))
    with pytest.raises(ValueError) as raised:
        SupervisorConfig.from_file(config_path)
    assert "secret-value" not in str(raised.value)
    assert "secret-value" not in repr(raised.value.args)
    assert raised.value.__context__ is None


@pytest.mark.parametrize("capacity", [0, 65, "many"])
def test_capacity_is_a_bounded_operator_setting(tmp_path: Path, capacity: object) -> None:
    path = tmp_path / "supervisor.json"
    data = {
        "data_dir": str(tmp_path),
        "profiles_file": str(tmp_path / "profiles.json"),
        "credential_file": str(tmp_path / "credential"),
        "identity": {"installation_id": str(uuid4()), "host_id": "host-one"},
    }
    path.write_text(json.dumps(data))
    assert SupervisorConfig.from_file(path).capacity == 8
    path.write_text(json.dumps({**data, "capacity": 64}))
    assert SupervisorConfig.from_file(path).capacity == 64
    path.write_text(json.dumps({**data, "capacity": capacity}))
    with pytest.raises(ValueError, match="capacity"):
        SupervisorConfig.from_file(path)
