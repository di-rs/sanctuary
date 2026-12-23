# Deploy the CLI Playground

The public Playground is offline, and no deployment is maintained for it. The
[server setup](../../../infra/README.md) runs Boxie only. Bringing the Playground
back is planned after backups and a tested restore.

A deployment needs its own PostgreSQL database and login, a Boxie consumer key,
a private data directory and a reverse proxy with TLS. The image is the
`playground` target of the [application Dockerfile](../../../infra/images/App.Dockerfile).
Apply the schema migration before starting the web process. Expose the terminal
and catalog routes. Keep `/api/deployments`, `/api/pull-requests` and
`POST /api/environments` private.
[Database lifecycle](database.md) · [Configuration](../README.md#configure-the-backend)
