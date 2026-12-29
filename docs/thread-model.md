# Sanctuary threat model

Use this model for changes to input handling, authentication, sandboxing,
persistence, CI publication, or infrastructure. Protect host integrity, session
and consumer isolation, credentials, artifact integrity, lifecycle state, and
service availability. User files and terminal contents may contain sensitive data.

Advisory secret scans must not publish credential values and run without credential verification or container network access.

## Trust boundaries

- **Operator to server:** The operator administers the server and reaches the Boxie
  API over SSH only. The API publishes its port on loopback, and nothing else does.
  A root login therefore controls every sandbox and consumer credential.
- **Local CLIs:** Arguments, stdin, files, and filenames are untrusted. Commands
  run with the invoking user's permissions; parsing must not cause unintended
  reads, writes, or execution.
  Shish history can contain sensitive command arguments. Every new history file
  must have owner-only permissions from creation, including during editor sync
  and at interactive exit.
  Kara's atomic saves must preserve existing owner, group, mode, and access ACLs
  or fail before replacement. Staging files must not expose content through inherited
  access rules. Errors after replacement must report committed data with uncertain
  durability rather than an unchanged destination.
- **Browser to playground:** HTTP requests and terminal frames are untrusted.
  [Routes](../tools/cli-playground/src/cli_playground/routes.py) check origins and
  session bindings. Preserve session authorization across reconnects and revision
  changes. Origin checks do not authenticate arbitrary clients or prevent abuse.
- **Playground to Boxie:** The [private API](../packages/boxie/README.md) derives
  consumer identity from credentials and enforces resource ownership. Keep
  consumer and supervisor credentials separate and out of browser responses.
  Boxie authenticates each sandbox request and includes an opaque fingerprint of
  its installation ID and the resolved consumer in its private response. Playground
  binds it to the Boxie origin and sandbox ID before accepting a later stop 404.
  A rotated or temporary drain key proves the same ownership only when Boxie
  authenticates it for that consumer on the same installation. Assign a new
  installation ID when replacing Boxie.
  Operators grant job profiles to individual consumer IDs. Job consumers
  select an owned artifact and an exact command from a granted profile. Treat
  captured stdout and stderr as private consumer data in PostgreSQL and backups.
  Reserve output storage at admission and bound concurrent downloads per consumer
  and across the installation's API process. Enforce ownership and expiry on
  reads. Preserve submission keys after result expiry and
  require a new explicit submission when an authorized start has an unknown outcome.
- **Artifacts to host storage:** ZIPs and executable bytes remain untrusted after
  admission. Preserve path/type validation and expanded-byte limits in
  [Boxie extraction](../packages/boxie/src/boxie/persistence/artifact_files.py)
  and [playground validation](../tools/cli-playground/src/cli_playground/artifacts.py).
  Enforce consumer and installation artifact budgets on the owning supervisor.
  Keep staging and retired bytes charged until publication or physical cleanup
  settles the reservation. A lost acknowledgement can leave bytes on disk.
  Resolve it against PostgreSQL before collecting or releasing capacity.
  Valid executable headers do not establish trust. The optional command catalog
  is untrusted data with bounded bytes, tree size, strings, names and collections.
  Bind it to the expected head revision and exact executable digests. Persist its
  canonical digest in both upload intents and immutable revisions, including
  conflict checks on retries and recovery. Strip the sidecar before sending the
  executable bundle to Boxie. [Publication contracts](../tools/cli-playground/docs/previews.md#build-and-comparison-contract)
  define the limits and unavailable-baseline behavior.
- **Saved boxes to host kernel:** Sandboxes write files into a box, never the disk
  image itself, so the host kernel only mounts images that the
  [supervisor](../packages/boxie/src/boxie/sandbox/workspace.py) formatted. Mount them
  `nosuid,nodev`, and never run host programs on their contents. Give each box its own
  loop device and allow one run at a time, so no sandbox can open another box. Treat
  everything in a box as untrusted input to the next run, including startup files.
- **Saved boxes to backup storage:** The optional [box backup
  process](../packages/boxie/docs/configuration.md#back-up-saved-boxes) reads every
  consumer's box and holds the storage keys and the encryption password. Keep it apart from
  the supervisor, without the Docker socket or a published port. Give it only the `boxes`
  directory and its own database role, so that it cannot approve profiles or submit work. The storage provider sees
  only encrypted data, but its keys can delete the copies. A restored image is mounted by
  the host kernel, so restore only from storage that this installation wrote.
- **Catalog to browser and terminal:** Render metadata as text, never HTML.
  Shell-quote inserted tokens and reject control characters; never append Enter
  or placeholder operands. Changing the explorer must not replace a session or
  silently change the revision described. Digests establish artifact identity,
  not the truth of descriptions or the completeness of behavior-change badges.
  The command builder reads echoed shell drafts from xterm after OSC 133 prompt
  markers. These sandbox-controlled markers are advisory UI state, not a security
  boundary. Builder clicks send only a fixed Readline clear-line binding followed
  by validated, shell-quoted text; never derive terminal control sequences from
  metadata. Disable builder edits outside the observed prompt. Do not log drafts
  or send them to external search or telemetry services.
- **Sandbox to host:** Only the supervisor receives Docker access. Preserve
  [runsc isolation](../packages/boxie/src/boxie/sandbox/docker.py), the non-root
  user, disabled network, read-only root and artifacts, dropped capabilities,
  and resource limits, including during recovery. The supervisor supplies the
  read-only job capture executable. The workload can write to its output pipes.
  Only the capture process should be able to publish the completion record in
  the Docker log. In a terminal, a read-only program supplied the same way owns
  the PTY. The shell must not be able to write to that program's output stream,
  because the supervisor trusts its frames for sequence numbers and output limits.
  Terminal output stays in the sandbox's memory and never reaches the Docker log.
  The job log and `job_results` hold consumer output, so protect
  Docker's data directory like the database. Names in a job's saved files are
  untrusted at every reader, including the client that extracts them.
- **PR metadata to repository labels:** The pinned third-party label action reads
  trusted base-revision configuration with contents-read and PR-write permissions.
  Treat PR bodies, filenames, and event payloads as data; never execute PR code or
  interpolate these values into shell scripts. Author selections cannot request
  draft CI. Labels are advisory and do not replace branch protection.
- **PR build to publication:** PR source and build outputs are untrusted.
  Never execute PR-controlled scripts or binaries with publication or deployment
  credentials. Apply the same boundary to benchmark reporting and release
  automation. The [CLI test check](../.github/workflows/boxie-cli-tests.yml) builds
  PR code and runs it in Boxie on a disposable runner with a read-only token and no
  secrets. Its cargo build scripts run on that runner, outside a sandbox. Never move
  this check to the server. The gateway validates command metadata without executing
  uploaded code.
  Contributors run selected browser demos inside the disposable local playground and
  publish WebM recordings of synthetic session data. Treat the checkout and its
  build scripts as trusted local code. PR policy only reads the attachment links.
- **Local fixture recipes and recordings:** CLI test catalogs and their reference
  commands are trusted repository code, executed with the developer's permissions.
  Marked CLI README examples run as test code under the same permissions locally
  and in the unprivileged PR test jobs.
  Temporary test workspaces do not sandbox host access. `cli-testing record`
  stages output outside committed fixtures; `apply` is an explicit promotion of a
  reviewed capture. Validate catalog ownership, allowed paths, input/expectation
  hashes, reference identity, completion, and shared-file conflicts before writes.
  A recording's provenance is consistency metadata, not authentication of an
  arbitrary downloaded artifact.

## Review priorities

Trace attacker-controlled input to the affected asset; state required credentials,
reachability, impact, and the control bypassed. Prioritize cross-session or
cross-consumer access, sandbox escape, archive traversal, resource exhaustion,
secret disclosure, and privileged execution of PR-controlled code.

Check rejected requests, stale attachments, retries, and recovery. Failures must
not leave unauthorized sessions, published files, or indefinite capacity
reservations. Keep terminal contents and credentials out of logs and metrics.
Distinguish local CLI failures from remotely reachable service vulnerabilities.

Source badge generation runs with read-only access; its write-capable publisher never executes repository code or artifact contents.

## Deployment assumptions

The public [documentation site](../tools/docs-site/README.md) runs separately
on Vercel. A push to `master` lets Vercel build the merged revision with read
access to the full repository. Review build scripts, dependency changes and
imports from outside the site directory before merge. The build runs the
frontend audit and publishes only `tools/docs-site/dist/`, including package
manuals, examples and benchmark data. Keep private service credentials out of
this project. The site needs no access to Boxie or the shared host.

The [server](../infra/README.md) follows `master` and runs its scripts as root, so
anyone who can merge to `master` controls the server. It reads the public
repository without a credential. Images are pinned by digest in
`infra/release.env`. Only the publish workflow on `master` holds a registry write
token.

PostgreSQL and Boxie share an internal Docker network, and traffic on it is not
encrypted. Each service mounts only its own credentials from the installation's private
volume, which the setup container and the backup script mount whole. Backups are optional
and encrypted before they leave the server. The server's storage key can also delete them,
so a compromised server could.

On a developer's machine the same file is for trusted scripts and disposable data. Without
`runsc`, `sdev boxie` falls back to `runc`, so sandboxes share the host kernel. The server
script never falls back.

The opt-in [playground development Compose stack](../tools/cli-playground/compose.dev.yml)
uses real CLI binaries and PTYs inside one non-root container, backed by the
terminal transport test harness. It is for trusted local code and disposable data,
not untrusted PR execution: sessions share a container and its private development
network, and have no gVisor isolation. Publish only its loopback UI
port; never mount host directories, production credentials, or the Docker socket.
Local Linux command verification runs trusted checkout code as an unprivileged
BuildKit user. Native Boxie verification uses a disposable Linux amd64 Docker
engine with runsc. On macOS, the selected Lima guest receives tracked files and
non-ignored untracked files from the checkout.

The optional ARM64 CLI verification VM boots a trusted local kernel and read-only
factory image. Its second read-only disk contains only the built commands and
package fixtures. The guest has no network interface or host directory mount.
An unprivileged user runs the commands with temporary guest storage.

The local-dev launcher scopes Compose resources by canonical worktree path; Docker
allocates the published loopback port. Session files use a Docker-managed, project-scoped volume removed by `local-dev down`. PostgreSQL remains private to each project.
Its development-only adapter translates loopback Host ports to the internal
authority after requiring any Origin to match the original Host exactly. It
rejects non-loopback hosts and duplicate authorities; production host validation
is unchanged. Its runner lives outside the installed playground package and
production images.

Only the playground should be public on the application host. Confirm that Boxie,
Docker, PostgreSQL, and metrics remain private; verify TLS, proxy/Host
handling, authentication, and operator-only writes to profiles and storage.
Confirm native Linux/gVisor enforcement rather than assuming container isolation.

Public admission rate limits, credential rotation, backup access, and retention
need operator confirmation. Capacity limits alone do not establish abuse controls.
An already-compromised operator, host kernel, or Docker daemon is outside this
application-level model; paths for untrusted inputs to gain that access are in scope.

Update this model when boundaries or deployment assumptions change. This file
informs repository reviews; it does not configure Codex Security Cloud monitoring.
Its structure follows [OpenAI's threat-model guidance](https://learn.chatgpt.com/docs/security/threat-model).
