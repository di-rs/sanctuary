"""The command-line consumer retries safely, never resubmits work and extracts carefully."""

import hashlib
import io
import json
import zipfile
from base64 import b64encode
from collections.abc import Callable
from pathlib import Path
from uuid import UUID, uuid4

import httpx
import pytest
from boxie.client.command import FAILURE, execute, parser, report
from boxie.client.jobs import COMMAND, JobClient, JobError, JobOutcome, pack, read_tree, save_files

JOB = UUID("11111111-1111-4111-8111-111111111111")


def bundle(files: dict[str, bytes], executable: str = "") -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        for name, content in files.items():
            info = zipfile.ZipInfo(name)
            info.external_attr = (0o100755 if name == executable else 0o100644) << 16
            archive.writestr(info, content)
    return buffer.getvalue()


class Api:
    """Remember accepted keys and artifacts as Boxie does, and fail when told to."""

    def __init__(
        self, files: bytes | None = None, final: str = "failed", consumer: str = "one"
    ) -> None:
        self.consumer = consumer
        self.artifacts: dict[str, bytes] = {}
        self.uploads: list[bytes] = []
        self.jobs: dict[str, dict[str, object]] = {}
        self.outages: list[Callable[[httpx.Request], httpx.Response]] = []
        self.states = ["queued", "running", final]
        self.files = files

    def __call__(self, request: httpx.Request) -> httpx.Response:
        if self.outages:
            return self.outages.pop(0)(request)
        path = request.url.path
        if path == "/v1/consumer":
            return httpx.Response(200, json={"id": self.consumer})
        if path.startswith("/v1/artifacts/"):
            identifier = path.rsplit("/", 1)[1]
            if request.method == "DELETE":
                self.artifacts.pop(identifier, None)
                return httpx.Response(204)
            content = request.read()
            assert request.headers["X-Content-SHA256"] == hashlib.sha256(content).hexdigest()
            self.artifacts[identifier] = content
            self.uploads.append(content)
            return httpx.Response(201, json={})
        if path == "/v1/jobs":
            body, key = json.loads(request.read()), request.headers["Idempotency-Key"]
            if key not in self.jobs:
                if body["artifact_id"] not in self.artifacts:
                    return httpx.Response(404, json={"detail": "artifact not found"})
                self.jobs[key] = body
            elif self.jobs[key] != body:
                return httpx.Response(409, json={"detail": "idempotency key reused"})
            return httpx.Response(202, json={"id": str(JOB), "state": "queued"})
        if path.endswith("/files"):
            assert self.files is not None
            digest = hashlib.sha256(self.files).hexdigest()
            return httpx.Response(200, content=self.files, headers={"X-Content-SHA256": digest})
        if path.endswith("/result"):
            return httpx.Response(
                200,
                json={
                    "exit_code": 7,
                    "stdout_base64": b64encode(b"out\xff").decode(),
                    "stderr_base64": b64encode(b"err\n").decode(),
                    "truncated": False,
                    "files_bytes": len(self.files or b""),
                    "files_omitted": False,
                },
            )
        state = self.states.pop(0) if len(self.states) > 1 else self.states[0]
        return httpx.Response(200, json={"id": str(JOB), "state": state})

    def client(self) -> JobClient:
        clock = [0.0]

        def sleep(seconds: float) -> None:
            clock[0] += seconds

        http = httpx.Client(transport=httpx.MockTransport(self), base_url="http://boxie")
        return JobClient(http, sleep=sleep, monotonic=lambda: clock[0])


def lost(request: httpx.Request) -> httpx.Response:
    raise httpx.ReadError("connection lost", request=request)


def test_run_reports_the_scripts_output_files_and_exit_code(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capfdbinary: pytest.CaptureFixture[bytes],
) -> None:
    script, data = tmp_path / "job.sh", tmp_path / "data.csv"
    script.write_text("wc -l /opt/artifact/data.csv\n")
    data.write_text("a\n")
    api = Api(files=bundle({"report/a.txt": b"saved", "tool": b"#!"}, executable="tool"))
    args = parser().parse_args(
        ["run", str(script), "--input", str(data), "--files", str(tmp_path / "saved")]
    )
    sent: list[bytes] = []
    client = api.client()
    submit = client.submit

    def recording(
        archive: bytes, key: str, box: UUID | None = None, *, dry_run: bool = False
    ) -> UUID:
        sent.append(archive)
        return submit(archive, key, box, dry_run=dry_run)

    monkeypatch.setattr(client, "submit", recording)
    assert execute(args, client) == 7
    captured = capfdbinary.readouterr()
    assert captured.out == b"out\xff" and b"err\n" in captured.err
    assert (tmp_path / "saved/report/a.txt").read_bytes() == b"saved"
    assert (tmp_path / "saved/tool").stat().st_mode & 0o100
    with zipfile.ZipFile(io.BytesIO(api.uploads[0])) as archive:
        assert archive.namelist() == ["data.csv", "run.sh"]
    [body] = api.jobs.values()
    assert body["command"] == list(COMMAND) and not api.artifacts


def test_a_repeated_key_and_lost_replies_create_one_job() -> None:
    api = Api()
    client = api.client()
    archive = pack(b"echo hi\n", {})
    api.outages = [lost, lambda _: httpx.Response(503, json={"detail": "restarting"})]
    assert client.submit(archive, "nightly") == JOB
    assert client.submit(archive, "nightly") == JOB
    assert len(api.jobs) == 1 and archive == pack(b"echo hi\n", {})
    with pytest.raises(JobError, match="HTTP 409"):
        client.submit(pack(b"echo changed\n", {}), "nightly")


def test_a_failed_clean_up_still_returns_the_accepted_job() -> None:
    def refuse_deletes(request: httpx.Request) -> httpx.Response:
        return lost(request) if request.method == "DELETE" else api(request)

    api = Api()
    client = api.client()
    client.http = httpx.Client(
        transport=httpx.MockTransport(refuse_deletes), base_url="http://boxie"
    )
    assert client.submit(pack(b"echo hi\n", {}), "nightly") == JOB


def test_inputs_with_the_same_name_are_refused(tmp_path: Path) -> None:
    script = tmp_path / "job.sh"
    script.write_text("true\n")
    arguments = ["run", str(script)]
    for directory in ("previous", "current"):
        (tmp_path / directory).mkdir()
        (tmp_path / directory / "data.csv").write_text(directory)
        arguments += ["--input", str(tmp_path / directory / "data.csv")]
    api = Api()
    with pytest.raises(JobError, match="same name"):
        execute(parser().parse_args(arguments), api.client())
    assert not api.jobs


def test_a_directory_is_sent_by_relative_name_without_links(tmp_path: Path) -> None:
    script = tmp_path / "script.sh"
    script.write_text("true")
    tree = tmp_path / "tree"
    (tree / "a/b").mkdir(parents=True)
    (tree / "a/b/data").write_bytes(b"\0data")
    (tree / "top").write_text("top")
    api = Api()
    arguments = ["run", str(script), "--detach", "--directory", str(tree)]
    assert execute(parser().parse_args(arguments), api.client()) == 0
    with zipfile.ZipFile(io.BytesIO(api.uploads[0])) as archive:
        files = {name: archive.read(name) for name in archive.namelist()}
    assert files == {"run.sh": b"true", "a/b/data": b"\0data", "top": b"top"}
    (tmp_path / "top").write_text("other")
    with pytest.raises(JobError, match="also in the directory"):
        execute(parser().parse_args([*arguments, "--input", str(tmp_path / "top")]), api.client())
    (tree / "link").symlink_to("top")
    with pytest.raises(JobError, match="link is a link"):
        read_tree(tree)
    with pytest.raises(JobError, match="not a directory"):
        read_tree(script)


def test_an_unconfirmed_submission_names_the_key_to_retry(
    tmp_path: Path, capfd: pytest.CaptureFixture[str]
) -> None:
    script = tmp_path / "job.sh"
    script.write_text("true\n")
    api = Api()
    api.outages = [lost] * 200
    with pytest.raises(JobError, match="stayed unavailable"):
        execute(parser().parse_args(["run", str(script)]), api.client())
    assert "retry safely with --key " in capfd.readouterr().err


@pytest.mark.parametrize("failure", [KeyboardInterrupt, ValueError])
def test_a_submission_cut_short_names_the_key_to_retry(
    tmp_path: Path, capfd: pytest.CaptureFixture[str], failure: type[BaseException]
) -> None:
    def cut_short(_: httpx.Request) -> httpx.Response:
        raise failure

    script = tmp_path / "job.sh"
    script.write_text("true\n")
    api = Api()
    api.outages = [cut_short]
    with pytest.raises(failure):
        execute(parser().parse_args(["run", str(script)]), api.client())
    assert "retry safely with --key " in capfd.readouterr().err


def test_a_server_error_after_admission_does_not_run_the_script_again(
    tmp_path: Path, capfd: pytest.CaptureFixture[str]
) -> None:
    script = tmp_path / "job.sh"
    script.write_text("true\n")
    api = Api()

    def accept_then_fail(request: httpx.Request) -> httpx.Response:
        response = api(request)
        if request.url.path == "/v1/jobs" and response.status_code == 202:
            replies.append(response)
            return response if len(replies) > 1 else httpx.Response(500)
        return response

    replies: list[httpx.Response] = []
    client = api.client()
    client.http = httpx.Client(
        transport=httpx.MockTransport(accept_then_fail), base_url="http://boxie"
    )
    assert execute(parser().parse_args(["run", str(script), "--detach"]), client) == 0
    assert capfd.readouterr().out.strip() == str(JOB)
    assert len(replies) == 2 and len(api.jobs) == 1


def test_a_concurrent_run_of_the_same_key_returns_the_same_job() -> None:
    api = Api()
    first, second = api.client(), api.client()
    archive = pack(b"echo hi\n", {})

    def other_run_wins(request: httpx.Request) -> httpx.Response:
        if request.method == "PUT":
            assert first.submit(archive, "nightly") == JOB
            return httpx.Response(409, json={"detail": "artifact ID is in use"})
        return api(request)

    second.http = httpx.Client(
        transport=httpx.MockTransport(other_run_wins), base_url="http://boxie"
    )
    assert second.submit(archive, "nightly") == JOB
    assert len(api.jobs) == 1


def test_a_refused_job_leaves_no_uploaded_input() -> None:
    api = Api()

    def refuse_job(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/v1/jobs" and api.artifacts:
            return httpx.Response(422, json={"detail": "command is not allowed"})
        return api(request)

    client = api.client()
    client.http = httpx.Client(transport=httpx.MockTransport(refuse_job), base_url="http://boxie")
    with pytest.raises(JobError, match="HTTP 422: command is not allowed"):
        client.submit(pack(b"echo hi\n", {}), "nightly")
    assert not api.artifacts and not api.jobs


def test_an_unusable_files_directory_is_refused_before_the_script_runs(tmp_path: Path) -> None:
    script = tmp_path / "job.sh"
    script.write_text("true\n")
    api = Api()
    with pytest.raises(JobError, match="not empty"):
        execute(parser().parse_args(["run", str(script), "--files", str(tmp_path)]), api.client())
    assert not api.jobs


def test_consumers_sharing_a_key_and_script_use_separate_artifacts() -> None:
    artifacts = []
    for consumer in ("one", "two", "one"):
        api = Api(consumer=consumer)
        api.client().submit(pack(b"echo hi\n", {}), "nightly")
        artifacts.append(api.jobs["nightly"]["artifact_id"])
    assert artifacts[0] == artifacts[2] != artifacts[1]


@pytest.mark.parametrize(
    ("final", "message"),
    [("outcome_unknown", "Check its effects"), ("not_started", "stopped before it started")],
)
def test_jobs_without_a_result_are_not_reported_as_failures_of_the_script(
    final: str, message: str
) -> None:
    with pytest.raises(JobError, match=message):
        Api(final=final).client().wait(uuid4())


def test_permanent_errors_and_long_outages_stop() -> None:
    api = Api()
    api.outages = [lambda _: httpx.Response(403, json={"detail": "job profile not granted"})]
    with pytest.raises(JobError, match="HTTP 403: job profile not granted"):
        api.client().submit(pack(b"", {}), "key")
    api.outages = [lost] * 1000
    with pytest.raises(JobError, match="stayed unavailable"):
        api.client().wait(JOB)


def test_unsafe_inputs_and_saved_names_are_rejected(tmp_path: Path) -> None:
    with pytest.raises(JobError, match=r"cannot be named run\.sh"):
        pack(b"", {"run.sh": b""})
    for name in ("../escape", "/etc/escape"):
        with pytest.raises(JobError, match="outside"):
            save_files(bundle({name: b"x"}), tmp_path / "out")
    assert not (tmp_path / "escape").exists()
    (tmp_path / "out/existing").write_text("keep")
    with pytest.raises(JobError, match="not empty"):
        save_files(bundle({"new": b"x"}), tmp_path / "out")
    assert FAILURE == 125


def test_box_commands_and_a_run_in_a_box(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    box = str(uuid4())
    seen: list[tuple[str, str, object]] = []
    api = Api(final="succeeded")

    def answer(request: httpx.Request) -> httpx.Response:
        if not request.url.path.startswith("/v1/boxes"):
            return api(request)
        body = json.loads(request.read() or b"null")
        seen.append((request.method, request.url.path, body))
        view = {
            "id": box,
            "workspace_bytes": 32 * 1024 * 1024,
            "last_used_at": "2026-12-25T10:00:00Z",
            "run_id": None,
        }
        if request.method == "GET":
            saved = view | {"backed_up_at": view["last_used_at"]}
            return httpx.Response(200, json={"boxes": [view, saved]})
        return httpx.Response(204 if request.method == "DELETE" else 201, json=view)

    http = httpx.Client(transport=httpx.MockTransport(answer), base_url="http://boxie")
    client = JobClient(http, sleep=lambda _: None)
    for arguments in (["create", "--megabytes", "32"], ["create"], ["list"], ["delete", box]):
        assert execute(parser().parse_args(["box", *arguments]), client) == 0
    assert seen == [
        ("POST", "/v1/boxes", {"workspace_bytes": 32 * 1024 * 1024}),
        ("POST", "/v1/boxes", {}),
        ("GET", "/v1/boxes", None),
        ("DELETE", f"/v1/boxes/{box}", None),
    ]
    assert capsys.readouterr().out.splitlines() == [
        box,
        box,
        f"{box} 32M 2026-12-25T10:00:00Z idle not-backed-up",
        f"{box} 32M 2026-12-25T10:00:00Z idle backed-up",
    ]
    script = tmp_path / "job.sh"
    script.write_text("true\n")
    execute(parser().parse_args(["run", str(script), "--box", box, "--detach"]), client)
    [job] = api.jobs.values()
    assert job["box_id"] == box and "dry_run" not in job
    with pytest.raises(JobError, match="needs --box"):
        execute(parser().parse_args(["run", str(script), "--dry-run"]), client)
    execute(
        parser().parse_args(["run", str(script), "--box", box, "--dry-run", "--detach"]), client
    )
    assert [job.get("dry_run") for job in api.jobs.values()] == [None, True]


def test_a_dry_run_lists_changes_without_terminal_control_codes(
    capsys: pytest.CaptureFixture[str],
) -> None:
    changes = [{"kind": "added", "path": "é\x1b[2J\n"}, {"kind": "deleted", "path": "old/"}]
    report(uuid4(), JobOutcome(0, b"", b"", False, None, False, changes, True), None)
    assert capsys.readouterr().err.splitlines()[1:] == [
        "  added    é\\x1b[2J\\n",
        "  deleted  old/",
        "boxie: the list is incomplete",
    ]
    report(uuid4(), JobOutcome(0, b"", b"", False, None, False, []), None)
    assert "changes nothing" in capsys.readouterr().err


def test_a_run_waits_briefly_for_its_box_but_not_for_storage() -> None:
    def in_use(_: httpx.Request) -> httpx.Response:
        return httpx.Response(409, json={"detail": "box is in use by another run"})

    api = Api()
    client = api.client()
    archive = pack(b"echo hi\n", {})
    client.submit(archive, "first")
    refusals = [2]

    def answer(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/v1/boxes":
            return httpx.Response(507, json={"detail": "box storage capacity reached"})
        if request.url.path == "/v1/jobs" and refusals[0]:
            refusals[0] -= 1
            return in_use(request)
        return api(request)

    client.http = httpx.Client(transport=httpx.MockTransport(answer), base_url="http://boxie")
    assert client.submit(archive, "first") == JOB and refusals == [0]
    refusals[0] = 1000
    with pytest.raises(JobError, match="box is in use") as refusal:
        client.submit(archive, "first")
    assert refusal.value.refused and refusals[0] > 980
    started = client.monotonic()
    with pytest.raises(JobError, match="HTTP 507"):
        client.create_box(None, "box")
    assert client.monotonic() == started
