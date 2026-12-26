# Boxie consumer API

Upload an artifact, then run an approved job over HTTP or connect an interactive
terminal over WebSocket. You need the private API URL and a consumer secret
from your operator. Keep the secret on your server.

- [Manage artifacts and sandboxes](#manage-artifacts-and-sandboxes)
- [Submit a job and retrieve its result](#submit-a-job-and-retrieve-its-result)
- [Cancel a job](#cancel-a-job)
- [Connect a terminal](#connect-a-terminal)
- [Check service health](#check-service-health)
- [Follow a request through logs](#follow-a-request-through-logs)

## Manage artifacts and sandboxes

Every resource request and terminal handshake requires a consumer Bearer secret.
Resources owned by another consumer return 404. Treat resource UUIDs as opaque
identifiers.

| Operation | Request and response |
| --- | --- |
| Upload artifact | `PUT /v1/artifacts/{uuid}`, raw ZIP, `X-Content-SHA256`; 201 new, 200 exact retry |
| Retire artifact | `DELETE /v1/artifacts/{uuid}`; 204 |
| Create sandbox | `POST /v1/sandboxes`, `Idempotency-Key`, `{"artifact_id":"UUID"}`; 202 with status |
| Inspect sandbox | `GET /v1/sandboxes/{uuid}`; 200 with status |
| Stop sandbox | `DELETE /v1/sandboxes/{uuid}`; 200 with status |
| Terminal | `WS /v1/sandboxes/{uuid}/terminal` |
| Create box | `POST /v1/boxes`, `Idempotency-Key`, `{}` or `{"workspace_bytes":BYTES}`; 201 new, 200 exact retry |
| List or inspect boxes | `GET /v1/boxes`, `GET /v1/boxes/{uuid}`; 200 |
| Delete box | `DELETE /v1/boxes/{uuid}`; 204, or 409 while a run uses it |

To keep files between runs, create a [saved box](boxes.md) and add its `box_id` to a
sandbox or job request. A job can also set `"dry_run": true` to
[leave the box unchanged](boxes.md#try-a-script-without-keeping-its-changes).

### Request sequence

1. Upload a ZIP under a new artifact UUID. Set `X-Content-SHA256` to the digest
   of the ZIP bytes. An exact retry returns 200 instead of 201; reusing the UUID
   with a different digest returns 409.
2. Create a sandbox with `{"artifact_id":"UUID"}` and an `Idempotency-Key`.
   The 202 response means the request was accepted; inspect its state before
   connecting a terminal.
3. Use the returned sandbox `id` to inspect it, attach a terminal, or stop it.
4. Retire the artifact when it is no longer needed for new sandboxes. Boxie
   keeps its files until existing sandbox references have been released.

Uploads return HTTP 429 when the consumer or installation artifact budget cannot
cover staging. A valid exact retry of an active artifact still returns 200.
Retire unused artifacts and wait for collection before retrying a new upload.
[Artifact storage budgets](configuration.md#artifact-storage-budgets)

Sandbox status includes `id`, `state`, `created_at`, `absolute_deadline`,
`reason`, and `cleanup_pending`. A stop can leave cleanup pending: capacity is
released only after container deletion is confirmed.

### Creation and retries

Sandbox POST accepts only `artifact_id` and an optional `box_id`. Boxie resolves its default shell, TERM,
limits and lifetime settings before admission and retains the accepted snapshot
for retries and recovery. Profile, command, environment, policy, and other unknown
fields are rejected.

Reuse an idempotency key only for the same request; changing the request conflicts
with the previously accepted specification.

| Status | Meaning |
| --- | --- |
| 422 | Invalid request body |
| 409 | Retry conflicts with an accepted request, or another run is using the box |
| 429 | Sandbox capacity is exhausted |
| 507 | The storage budget for boxes is exhausted; delete a box or ask the operator |
| 503 | The supervisor is unavailable |

Artifact UUIDs are unique across all consumers, while idempotency keys belong to
one. If you derive an artifact UUID from your own key, include the consumer ID
from `GET /v1/consumer`. It stays the same when your secret is rotated.

An API restart preserves resource IDs, idempotency records, and capacity accounting.
The supervisor continues draining terminal output independently.

## Submit a job and retrieve its result

1. Upload the input ZIP and save its artifact ID. Ask the operator for a job
   profile granted to your consumer and the exact command arguments it permits.
2. Send `POST /v1/jobs` with an `Idempotency-Key`. Save the key before sending.
   For example, an operator can approve the following command to count bytes in
   an uploaded `input.txt`.

   ```json
   {
     "artifact_id": "11111111-1111-4111-8111-111111111111",
     "profile_id": "batch",
     "command": ["/usr/bin/wc", "-c", "/opt/artifact/input.txt"]
   }
   ```

3. Save the `id` from the HTTP 202 response. Poll `GET /v1/jobs/{id}` from any
   client authenticated as the same consumer. Both calls return `id` and `state`.
   If you lose the submission response, repeat the identical request with its
   original key. Changing the input or reusing a job key for a sandbox returns 409.
4. On `succeeded` or `failed`, read `GET /v1/jobs/{id}/result`. Decode
   `stdout_base64` and `stderr_base64` independently. The response includes the
   integer `exit_code` and a `truncated` flag. Boxie keeps the first bytes it
   reads across both streams up to one shared limit and drains the rest until exit.
5. If `files_bytes` is above zero, download the files the job saved from
   `GET /v1/jobs/{id}/files`. The response is a ZIP with its digest in
   `X-Content-SHA256`. `files_omitted` means the job left files that Boxie could
   not save. Treat names and contents as untrusted when you extract them.
   [What a job can save](execution.md#files-a-job-saves)
6. After a dry run, `changes` lists each `path` in the box with its `kind`: `added`,
   `modified` or `deleted`. It is `null` for every other job. `changes_omitted` means
   that the list is incomplete. Bytes that are not UTF-8 appear as `\\xNN`. Treat the
   paths as untrusted.

| State | What the client can establish |
| --- | --- |
| `queued` | Boxie accepted the request. A worker can still claim the first start before the deadline. |
| `starting` | Boxie committed start authorization. Docker's acknowledgement may still be pending. |
| `running` | Docker acknowledged start. The command may finish before the next poll. |
| `succeeded` / `failed` | Boxie committed the output and observed exit code. Zero means success. |
| `not_started` | The job stopped before Boxie authorized a start. Cleanup may still be pending. |
| `outcome_unknown` | The command may have changed external state and may still be running. Confirm cleanup and check the effect before submitting again with a fresh key. |

The result and files endpoints return 409 while a result is unavailable and 410 once
the seven-day window after confirmed cleanup expires. The job ID, terminal
state and submission key remain available after expiry. A foreign job ID returns
404 on every read. The files endpoint also returns 404 when the job saved none. New submissions return 403 for a missing profile grant and
429 when execution capacity or result storage is full. A result download can
also return 429 while other downloads are in progress. Retry with the original
key for submission or the same URL for download. See the
[job recovery contract](execution.md#noninteractive-job-recovery).

## Cancel a job

Send `DELETE /v1/jobs/{id}` with the job owner's Bearer secret. The request
has no body or idempotency key. The `200` response includes the job's `id`,
`state`, and `cleanup_pending` at the time Boxie reads or records the stop.
For example, a cancellation that reaches Boxie before start authorization
can return:

```json
{"id":"11111111-1111-4111-8111-111111111111","state":"not_started","cleanup_pending":true}
```

| State in the response | What happens next |
| --- | --- |
| `not_started` | Boxie prevents start authorization and finishes any pending cleanup. |
| `starting` / `running` | Boxie records the stop. A verified completion can still commit before cleanup settles the job. Without a verified result, the job settles as `outcome_unknown`. |
| `succeeded` / `failed` | Boxie keeps the result through its existing retention window. |
| `outcome_unknown` | Boxie preserves the uncertain outcome and requests cleanup if it is still needed. The command may already have had effects. |

While `cleanup_pending` is `true`, Boxie has yet to confirm container absence.
Repeat the same `DELETE` to check cleanup or retry after a lost response. Each
retry returns the current state and preserves the original stop request. A
foreign or unknown job ID returns `404`. Boxie can accept cancellation during
a supervisor outage. If PostgreSQL is unavailable, retry after `503`.

## Connect a terminal

### Attach and send input

Open the terminal WebSocket and send an `attach` JSON text frame:

```json
{"type":"attach","attachment_order":1,"resume_after":0,"cols":80,"rows":24}
```

A successful attachment returns an epoch for that connection:

```json
{"type":"attached","epoch":1}
```

Use the returned epoch in subsequent controls. For example, send user input with:

```json
{"type":"input","epoch":1,"source":"user","data":"echo hello\n"}
```

Terminal-generated replies use `source: terminal`; they do not renew idle time.

### Order attachment attempts

An attachment order identifies a connection attempt; an epoch identifies the
accepted connection and prevents an older connection from controlling it.

Allocate a strictly increasing `attachment_order` for each sandbox execution,
from 1 to 9007199254740991. Every new attempt needs a higher order, including a
retry whose previous result is uncertain.

The supervisor saves the highest accepted order before acknowledging attachment.
Equal or older orders are rejected without changing the epoch or disconnect grace,
even if the old request was already travelling through a relay. Repeating an
accepted order does not replay its success.

A rejected cursor does not consume the order. If the journal cannot save an
attachment, the supervisor reports no successful attachment and disables execution
readiness until the pending state is persisted.

### Control and output frames

ACK, resize, heartbeat, and detach controls carry the current epoch.

| Frame or buffer | Format or limit |
| --- | --- |
| JSON control | At most 16 KiB of UTF-8, including JSON |
| Terminal size | 1-500 columns and 1-300 rows |
| Binary output | Eight-byte unsigned big-endian sequence, then at most 16 KiB of raw terminal (PTY) bytes |
| Retained output | At most 1 MiB of payload and 4096 frames |
| Status | JSON with `type: status` and a termination `reason` |

Output sequences start at one and continue across attachments. Acknowledge bytes
only after applying them; reconnect with the last applied sequence. A cursor older
than the retained output returns `stream_gap`; a cursor ahead of the output is invalid.

The supervisor keeps draining output even when no reader is connected. Replayed
bytes and control metadata do not count toward the cumulative 16 MiB PTY output limit.

### Replay and resize

Geometry controls identify the output sequence before a size change. Apply output
through that sequence before changing dimensions. Repeating the same dimensions
is safe.

After receiving `replay_complete`:

1. Drain pending output writes.
2. Request the terminal size.
3. Wait for `resized` before enabling user input.

Terminal-generated replies remain allowed during replay. Boxie retains dimensions
for each output frame and one current tail value, even if a resize acknowledgment
is lost. This orders frames and resize acknowledgments; it cannot establish the
exact kernel timing of bytes already queued in Docker.

### Heartbeats and disconnects

Send browser-origin heartbeat controls every ten seconds. After thirty seconds
without one, the supervisor disconnects the path. Relay-local WebSocket pings
do not renew that deadline.

A detected disconnect retains the terminal for its two-minute grace, subject to
the earlier absolute or idle deadline. A successful replacement
attachment receives a new epoch; stale controls cannot affect it.

A supervisor restart closes the WebSocket without a `status` frame. Until the
replacement has rejoined the terminal, handshakes can fail or return 503. Retry
with the same `resume_after`. The shell, its output sequence and its size are
preserved, and the two-minute grace starts again when the replacement rejoins.

The API provides output replay, not a saved screen snapshot. The
[playground](../../../tools/cli-playground/README.md#terminal-recovery) describes
how its browser client uses this protocol.

## Check service health

`GET /healthz` is unauthenticated liveness. Authenticated `GET /readyz` returns
the API release and SQL and supervisor readiness, with 503 when unavailable.
The supervisor's authenticated `/readyz` reports Docker, SQL, execution persistence and
whether it recently checked for new work. Access logs are disabled by both entry points.

## Follow a request through logs

Send an optional `X-Request-ID` with an authenticated HTTP request or WebSocket
handshake to correlate your own service logs with Boxie. Use one canonical,
lowercase UUID, for example `11111111-1111-4111-8111-111111111111`. Boxie returns
the selected ID in that header on application HTTP responses, including errors,
and WebSocket acceptance or HTTP denial. WebSocket frames stay unchanged.

A missing, malformed, uppercase, duplicate or comma-joined header gets a fresh
UUID. Unauthenticated requests and liveness probes also get fresh IDs, regardless
of a supplied value. IDs are diagnostic metadata and never replace credentials,
ownership checks or idempotency keys. Consumers can omit the header entirely.

### Correlate retries and later actions

Creation and a later stop are separate actions. Boxie saves their first accepted
origins with the sandbox and outbox, preserving them across retries and supervisor
restarts. Admission retries keep their own response IDs while the saved creation
origin stays unchanged. Use `sandbox_id` to join the resource's whole lifetime.
Periodic lifecycle steps have their own retry-stable IDs. Historical records
and unavailable telemetry lookups can omit the originating ID; resource
identifiers remain available.

Boxie requires no consumer package or shared logging runtime. See the
[operator logging guide](observability.md) for collection and searches.
