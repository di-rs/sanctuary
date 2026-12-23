# Sanctuary project direction

Sanctuary's main purpose is durable shell sandboxing. Someone submits a shell
script, it runs in an isolated sandbox, and its outcome is still there after a
disconnect, a crash or a restart. Where Sanctuary cannot know what happened, it says
so and leaves the decision to run again with the submitter.

Two components carry that purpose. [Boxie](../packages/boxie/README.md) owns
isolation, execution and recovery. [Shish](../packages/shish/README.md) is the shell
that runs inside it.

## Where the implementation stands

| Capability | Today |
| --- | --- |
| Run a script as a job | [Works](../packages/boxie/docs/run-a-script.md), in Shish with Ubuntu's utilities |
| Supervisor restart or crash | A running job continues and its result is recorded |
| Files a job writes | Saved with the result when written to `$BOXIE_OUTPUT` |
| Terminal sessions | Run Bash and end when the supervisor restarts |
| Losing the host | Not recovered |

Once Boxie has authorized a start, a missing completion record can leave the
outcome unknown. Boxie never runs the command again by itself, because a command can
change files or external systems before its result is lost. The
[execution and recovery contract](../packages/boxie/docs/execution.md) records
each case, and the [current architecture](architecture.md) maps the components.

## What comes next

1. **Recover from losing a host.** Restore the databases, artifacts and
   installation identity on a fresh host and exercise a real job. The
   [deployment review](../infra/docs/deployment-direction.md) describes that
   rehearsal.
2. **Run Shish in terminals**, with the same isolation as jobs. Reconnecting to a
   terminal after a supervisor restart is a separate, later question.
3. **Let users bring their own work.** Operators provision consumer identities,
   credentials and job profiles today. An account will register an app and grant
   it access to execution environments and integrations. Each account–app
   connection will have a stable consumer identity, so credential rotation
   preserves ownership of its jobs.

The [Shish durability plan](../packages/shish/docs/durability.md) covers later work
on retries and checkpoints. [Choosing a Sanctuary pilot](ideas/README.md) compares
possible first users and the alternatives they have.

## How the commands and harness contribute

Sanctuary also implements Unix commands in Rust, with a harness for building them
with coding agents. An agent can implement a command, but its output cannot be the
source of its own compatibility fixtures. Each package owns its interface, reference
cases, README example and benchmarks, and the shared harness checks them through the
compiled executable. The harness also checks Shish.

Script jobs use Ubuntu's utilities, because Sanctuary's versions do not accept every
option that existing scripts rely on. A Sanctuary command earns a place in the job
image when it matches the behavior scripts expect. New commands take second place to
the work above. The [Linux command roadmap](cli-roadmap.md) and the
[CLI development guide](cli-development.md) cover choosing and building one, and
the [browser playground](../tools/cli-playground/README.md) lets someone try a
built command on Boxie.

## Compatibility and product priorities

Four contracts contribute to durable shell sandboxing:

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
