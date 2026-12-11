# Contributing to Sanctuary

Sanctuary currently accepts changes from its maintainers only. Choose a command
or compatibility gap from the [Linux command roadmap](docs/cli-roadmap.md).
The [CLI development guide](docs/cli-development.md) covers package layout,
independent tests, local checks and browser recordings for pull requests.

Use the [default-branch merge policy runbook](docs/merge-policy.md) to resolve
drift reported during maintenance or verify changes to required checks.

For production database and schema changes, complete the **Risk Assessment** in
the PR description, including on Dependabot PRs. Describe the effect on the deployed
cluster, the evidence from existing data, and how an operator can recover. Reviewers
verify that evidence before resolving upgrade warnings. See [PostgreSQL data
preservation](packages/boxie/docs/database.md#preserve-data).

## Source comments

Use names, types and tests to explain what code does. Add a comment only when a
maintainer needs a constraint they cannot infer from the code, such as an external
protocol requirement or a required order of operations. Preserve public API
contracts, license notices and tooling directives. Remove obsolete comments and
commented-out code. Ruff checks Python for commented-out code with its ERA rules.
