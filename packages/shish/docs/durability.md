# Shish, Boxie, and durable execution

Boxie runs Shish scripts as [durable jobs](../../boxie/docs/run-a-script.md). A
running script survives a supervisor restart on the same host, and Boxie stores
its output, saved files and exit status. Boxie's terminals also run Shish. An open
terminal survives a supervisor restart, and its client can reconnect.

This page records the design behind that integration and the work that remains,
including Shish terminals, opt-in retries, checkpoints and recovery after losing
a host. Terminal commands do not become durable automatically. A caller submits
a job explicitly.

- [Integration boundary](#existing-boundary-and-first-integration)
- [Recovery behavior](#what-recovery-means)
- [Durable-job design](#explicit-durable-jobs)
- [Implementation stages](#implementation-stages)

## Existing boundary and first integration

Boxie's [consumer API](../../boxie/docs/consumer-api.md) admits an artifact under
authenticated ownership and capacity limits. The operator selects the image,
command, environment, and limits through a versioned
[profile](../../boxie/src/boxie/sandbox/profiles.py); consumers cannot substitute
an arbitrary image, command, or host path. The supervisor owns Docker access,
terminal transport, and dispatch. The
[execution contract](../../boxie/docs/execution.md) defines provisioning,
reconciliation, deadlines, and cleanup.

The [sandbox images](../../boxie/sandbox/Dockerfile) package Shish with Ubuntu's
utilities. The `shell` profile admits one absolute Shish command that reads
the consumer's script from the artifact, and the terminal image starts an
interactive Shish. Either way, preserve the non-root user, read-only
root/artifacts, disabled network, gVisor runtime, and resource limits.
Current `/workspace` and `/tmp` are ephemeral tmpfs mounts with `noexec`; putting
an executable there will not make it runnable. Put approved binaries in the
image or admitted artifact location instead.

```mermaid
flowchart LR
    User[Consumer and terminal client] --> API[Boxie API: admission and ownership]
    API --> DB[(SQL: admission, jobs, results and outbox)]
    API <--> Supervisor[Boxie supervisor]
    DB <--> Supervisor
    Supervisor --> Docker[Docker and gVisor]
    User <-->|terminal through authenticated relay| Supervisor
    Supervisor <-->|PTY bytes| Shell[Shish inside sandbox]
    Docker --> Shell
    Shell --> Programs[Approved image and artifact programs]
```

The terminal path shows Shish as the proposed terminal program. Jobs have no PTY;
the supervisor reads their output from the container's Docker log.
Terminal bytes travel through the supervisor relay, and bounded job results
are committed to PostgreSQL.

## What recovery means

Reattachment reconnects a client to a surviving process. Restart reruns work from
a defined initial state. Resume continues from an application-defined checkpoint.
These have different requirements and must have different acceptance tests.

| Failure | Current Boxie guarantee | Proposed shish integration | Durable-job requirement before claiming more |
| --- | --- | --- | --- |
| Browser or network disconnect | Reattach while execution survives and deadlines allow it; replay is bounded and can report a stream gap. | Same process and in-memory shell state may remain available; no replay of terminal input. | Separate job lifetime from attachment policy only through an explicit admitted policy. Persist output if replay beyond the current buffer is required. |
| API restart | Supervisor may continue execution; committed SQL admission/outbox survive if their storage survives. | Reconnect through the restored API within existing limits. | Keep job identity, owner, and result lookup independent of the HTTP connection. |
| Supervisor restart | An open terminal and a running job both continue. The replacement supervisor rejoins the terminal and records the job result. | The same process keeps its shell variables and foreground commands. Output beyond the retained amount is a stream gap. | Reconcile the previous attempt before any replacement; classify unknown results and preserve resource reservations. |
| Sandbox process/container loss | Lifecycle cleanup can converge; a lost process is not restored. | Files in tmpfs, shell memory, job table, and command progress are lost. | Restart only from durable declared inputs, or use a separately supported checkpoint protocol. |
| Host loss | Local artifacts, journals, and running processes may be unavailable; no cross-host process recovery is promised. | No automatic migration or resumption. | Off-host durable storage, owner fencing, orphan reconciliation, image availability, and a tested host replacement policy. |
| PostgreSQL outage | Boxie retains committed commands and enforces local deadlines; new admission is subject to readiness rules. | Shell execution does not gain a bypass around those limits. | Reconcile submitted intent and completion after recovery; never infer execution absence from a timeout. |
| Completion acknowledgement lost | Lifecycle operations reconcile physical facts. | A command may have changed files or external systems before its result was lost. | Record an uncertain outcome; query an authoritative receipt or require an explicit retry decision. |

The terminal protocol provides
[sequenced output replay](../../boxie/docs/consumer-api.md#connect-a-terminal), not
screen snapshots, persisted stdin, or process memory. The sandbox retains recent
output across a supervisor restart, not across its own loss. A finished cleanup says nothing
about whether a shell command completed successfully.

## Explicit durable jobs

Prefer runtime-mediated submission: the trusted Boxie supervisor owns the job lifecycle
and runs the admitted workload inside a sandbox. The shell is a workload frontend,
and Boxie runs the lifecycle. The shipped
[job contract](../../boxie/docs/consumer-api.md#submit-a-job-and-retrieve-its-result)
defines submission and result retrieval.

| Design | Benefit | Cost and decision |
| --- | --- | --- |
| Boxie-mediated jobs | Reuses admission, ownership, profile snapshots, SQL fences, and supervisor isolation. | Add explicit job/attempt state and durable input/output contracts. Recommended starting point. |
| Workers embedded in shish or each sandbox | Can expose shell-specific operations directly as durable steps. | Requires sandbox access to control credentials/network, routing and versioning of those workers, and recovery after worker/sandbox loss. Conflicts with the current trust boundary; reject as the initial design. |
| Detached process manager or terminal multiplexer | Useful for client disconnects while a host and process survive. | Does not provide host-loss recovery, side-effect reconciliation, or checkpointing. May complement terminal UX, not replace durable jobs. |
| Application checkpoints | Can resume supported long-running programs from durable progress. | Each program needs checkpoint validation and restore semantics. Do not infer support for arbitrary commands or pipelines. |
| Process/container checkpointing | Could preserve selected process state. | Requires a separate feasibility study for gVisor, kernel/runtime compatibility, open files, sockets, and restored credentials. No current support claim. |

Boxie's lifecycle records describe a run's state. They do not capture a subprocess's
memory, file descriptors, or shell AST evaluation position. A retried step must
reconcile an earlier attempt instead of blindly launching a second process.

### Identity, ownership, and immutable inputs

A durable submission needs an owner-scoped job ID and idempotency key, with a
canonical immutable specification. Changed specifications under the same key
must conflict. Each execution attempt needs its own ID, sandbox generation,
owner/host fence, start intent, observed start, and completion receipt. A
container ID alone is not a command identity or evidence that a process started once.

The specification must pin image digest, shish/Brush version, mode, artifact
hashes, working directory, arguments, approved environment version, locale,
resource limits, and retry policy. Secret references need explicit version and
rotation rules without persisting the secret in the job record. Recovery cannot
silently use a different image, mutable `PATH`, or current shell environment.
Do not snapshot a live interactive shell implicitly; require declared inputs.

### State that must persist

| State | Current behavior | Proposed durable-job contract |
| --- | --- | --- |
| Files | Image/artifacts are read-only; writable tmpfs disappears with execution. A job's `/workspace/output` is stored with its result in one transaction. | Versioned input manifests and durable output publication with checksums, ownership, retention, and atomic commit rules. Partial output remains marked incomplete. |
| Variables and cwd | Brush holds shell state in process memory. | Explicit initial environment and cwd. No implicit restoration of shell variables, functions, aliases, options, or open descriptors. |
| Output | Bounded terminal replay from the sandbox and the live supervisor. Bounded job stdout and stderr in PostgreSQL. | Separate bounded durable stdout/stderr objects with ordered offsets and terminal result metadata. Account for partial writes and duplicate delivery. |
| Progress | Process memory and external side effects. | An application checkpoint/receipt reference with schema/version and integrity checks, when that job type supports one. Heartbeats alone are liveness observations. |
| Completion | A job's exit status is committed before Boxie acknowledges it. Terminals record none. | Persist attempt identity, exit status or signal, result manifest, and publication receipt before acknowledging success. |

Neither command history nor terminal transcripts are a safe job specification.
Replaying `printf x >> file` may append twice. Exporting variables also misses
shell functions, current directories, file offsets, background processes, and
remote effects.

### Retries, cancellation, and deadlines

Default arbitrary commands to **no automatic execution retry after an uncertain
start or completion**. Classify attempts as not started, running, succeeded,
failed, cancelled with confirmation, or outcome unknown. A timeout is not proof
that the process stopped. Keep accounting and ownership until physical absence
or an authoritative completion receipt is established.

A retry is eligible only when absence of execution is proven, the operation has
an enforceable idempotency contract, or the submitter explicitly accepts duplicate
side effects. A key in SQL does not make an external command idempotent. External
systems need their own deduplication receipts; compensation is a separate action,
not evidence that an effect never happened.

Cancellation records desired stop durably, fences new starts, signals the owned
process group, escalates within a bound, and confirms cleanup. Preserve an
absolute deadline across attempts; a retry must not reset it. Keep resource,
output, idle, attachment, and job deadlines distinct. Recording a
stop is not a substitute for signalling and observing processes.

### Credentials and sensitive data

Keep Docker access, SQL credentials, and consumer/control
credentials outside the sandbox.

Persist only approved opaque IDs and bounded nonsecret facts in the journal, commands and
errors. Resolve sensitive specifications inside the supervisor from an
access-controlled store. Keep
terminal input/output, command text containing secrets, environment values, and
checkpoint contents out of logs and metrics. Output/checkpoint storage needs encryption,
owner authorization, retention, deletion, and size limits of its own.

## Implementation stages

D01 is in place for script jobs, and Boxie implements the main parts of D03–D06 for a single
attempt on one host. D02 and D07–D10 remain. The stages below describe the platform
design and its acceptance criteria.
Dependencies indicate the order in which the guarantees can be established.

| ID | Scope and dependency | Acceptance evidence |
| --- | --- | --- |
| D01 | Digest-pinned shish image and approved profile; depends on shell foundation. | Linux/gVisor launch, non-root/read-only/no-network enforcement, executable locations, and profile rejection tests. |
| D02 | Shish terminal transport gate; depends on D01. | PTY sizing, signals, foreground groups, disconnect/reconnect, stream gaps, deadlines, and supervisor restart showing no false resume claim. |
| D03 | Owner-scoped durable job/attempt schema and submission contract. | Changed-key conflicts, immutable inputs, generation fences, outcome-unknown states, and migration tests; no command execution yet. |
| D04 | Durable input/output storage and publication; depends on D03. | Owner isolation, checksums, quotas, partial publication, crash consistency, and retention. |
| D05 | Supervisor-mediated job lifecycle; depends on D03–D04. | Lost start/completion acknowledgements reconcile without duplicate launch. |
| D06 | Cancellation and absolute deadline enforcement; depends on D05. | Stop/start races, descendants, dependency outages, and cleanup accounting. |
| D07 | Opt-in retry policies and external receipts; depends on D05–D06. | Non-idempotent append example remains unknown instead of rerunning; deduplicated job type survives repeated dispatch. |
| D08 | Host-loss recovery; depends on D04–D07. | Lost local disk, fenced former owner, off-host restore, orphan cleanup, and pinned environment recreation. |
| D09 | One application checkpoint protocol; depends on D05. | Checkpoint integrity/version checks, interrupted publication, and measured restoration of that application only. |
| D10 | Credential/data-flow and operational release gate; depends on the selected implementation scope. | No sandbox control credentials; sensitive payload/history audit, restore drills, operator runbooks, and retention checks. |

Boxie's [execution contract](../../boxie/docs/execution.md) records the verified
recovery cases.
