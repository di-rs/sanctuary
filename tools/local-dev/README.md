# local-dev

Start a playground and PostgreSQL for the current Sanctuary checkout. From the
repository root with Docker Compose running, build the images and open the URL
printed when the services are ready.

```sh
uv run --locked local-dev start
```

`local-dev status` reports the worktree's services. `local-dev down` removes its
containers and disposable data. Install the standalone command with
`uv tool install ./tools/local-dev` from the repository root, or use `sdev
local` with the same flags.

`local-dev boxie up` starts a real Boxie with its own PostgreSQL and Temporal, and
`local-dev boxie run SCRIPT` runs a script on it. The short form is `sdev boxie`.
See [Run a script as a durable job](../../packages/boxie/docs/run-a-script.md). See the [local development guide](../../docs/local-development.md).
