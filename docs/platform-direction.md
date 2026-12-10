# Sanctuary project direction

Sanctuary's first priority is a harness for building standalone Rust commands
with coding agents. Each command gives a reviewer a concrete question to check.
Does it produce the expected bytes and exit status, what happens on failure,
and how does the release binary compare with the original on the same input?

An agent can implement a command, but its output cannot be the source of its
own compatibility fixtures. The package owns its interface, reference cases,
README example and benchmarks. The shared harness checks those artifacts through
the compiled executable. Add commands that exercise a different contract, such
as filesystem effects or multiple inputs. The [Linux command roadmap](cli-roadmap.md)
prioritizes those cases. The [CLI development guide](cli-development.md) takes a
contributor from choosing a reference to presenting a change for review.

## Platform responsibilities

Durable sandbox execution is a longer-term project. Boxie owns sandbox execution
and isolation. The browser playground lets someone try a built command on Boxie.
A developer can build and test the same command directly on their machine. Shish
is a local shell application built on Brush.

An account will register an app and grant it access to execution environments
and integrations. Each account–app connection will have a stable consumer
identity so credential rotation preserves ownership of its jobs. Operators
provision consumer identities and credentials today and explicitly grant the
job profiles each consumer can use. Self-service registration, integration
grants and environment setup are future platform work.

A self-hosted n8n team could run its invoice checker in Boxie. A support
engineer whose export must stay on their computer could try a Sanctuary
command in the browser. For the alternatives and criteria for choosing a
trial, see [Choosing a Sanctuary pilot](ideas/README.md).

## Where the implementation stands

Today, Boxie exposes a private consumer API for bounded Bash terminals and
[noninteractive jobs](../packages/boxie/docs/execution.md#noninteractive-job-recovery).
Temporal workers in its supervisor coordinate provisioning and cleanup; they do
not make shell processes or terminal sessions resumable after a supervisor restart.
The playground connects directly to that API, uploads preview binaries, and owns
its own preview and browser-session metadata.

Boxie ships a [fixed Ubuntu and Bash environment](../packages/boxie/docs/configuration.md#default-environment).
Job owners can [request cancellation](../packages/boxie/docs/consumer-api.md#cancel-a-job)
and inspect cleanup. Once a process was authorized to start, cancellation can
still yield an unknown outcome. Before promising host-loss recovery, restore
the databases, artifacts and installation identity on a fresh host and exercise
a real job. The [deployment review](../infra/docs/deployment-direction.md)
describes that rehearsal. The [current architecture](architecture.md) maps
the components.

## Compatibility and product priorities

The platform's goal is isolated shell workloads with explicit, tested recovery
guarantees. Four contracts contribute to that goal:

| Contract | Responsibility |
| --- | --- |
| Shell compatibility | Predictable arguments, quoting, expansion, pipelines, redirection, and exit statuses |
| Sandbox isolation | Enforced filesystem, network, process, resource, and ownership boundaries |
| Execution durability | Defined outcomes after disconnects, crashes, cancellation, and retries |
| Interactive experience | Prompts, completion, history, and job controls |

POSIX is a compatibility reference for the shell. Full conformance is not a
prerequisite for platform delivery. Prioritize correct common shell operations and
clear recovery semantics. Interactive features and compatibility edge cases are
not all platform release gates.

Shish embeds Brush and tracks the behavior verified through shish itself. Parser and runtime integration stay inside the shish package
until another component needs a shared API. Selecting a library or enabling its
POSIX mode does not establish conformance.

Shish's [compatibility reference](../packages/shish/docs/compatibility.md) records
the detailed compatibility inventory.
Record verified, partial, missing, and unverified behavior against the tested
library version, shell mode, and platform. For a gap, retain the applicable
standard section, a reproducer, expected and observed results, its cause and user
impact, any workaround, and test links. Track Bash extensions
separately. Upstream-reported limitations require reproduction before they become
confirmed shish defects.

Shell compatibility alone makes no operating-system-wide or complete utility-conformance
claim.

## Shell recovery limits

Shish runs locally. Boxie's default interactive environment runs Bash, and a
supervisor restart ends terminal processes. If the same host retains its PostgreSQL
data and supervisor volume, a consumer can retrieve a noninteractive job's outcome
by ID after a supervisor restart. Once Boxie has authorized a start, a missing
completion record can leave the outcome unknown. Running the command again
requires an explicit new submission.

Shell history and syntax trees do not provide execution checkpoints. A command
can change files or external systems before its result is lost; rerunning it can
repeat those effects. See Boxie's [execution and recovery contract](../packages/boxie/docs/execution.md)
for its current guarantees.

The [shish durability plan](../packages/shish/docs/durability.md) covers approved
shell integration and later work on retries, cancellation, and checkpoints.
