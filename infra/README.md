# Run Boxie on a laptop, in CI or on a server

[compose.yml](compose.yml) starts Boxie with everything it needs: the API, the
supervisor, PostgreSQL and Temporal. Laptops, CI and the server all use this
one file. They differ in where the images come from.

| Where | How it starts | Images |
| --- | --- | --- |
| Laptop or CI | `uv run --locked sdev boxie up` | Built from the checkout |
| Server | A timer runs [update.sh](server/update.sh) every five minutes | Pinned in [release.env](release.env) |

To try it on your machine, follow
[Run a script as a durable job](../packages/boxie/docs/run-a-script.md).

No server is running yet. Backups and the public Playground are not part of
this setup, so do not keep anything on a server that you cannot lose.
[Issue 38](https://github.com/di-rs/sanctuary/issues/38) tracks recovery from a
lost host.

## Publish a release

1. Run **Publish Boxie images** from GitHub Actions on `master`. It builds the
   three images, pushes them to GitHub's container registry and prints their
   digests in the run summary.
2. The first time, open each new package on GitHub and make it public. The
   server has no registry credentials.
3. Copy the three lines into [release.env](release.env) and merge that change.

The server applies any change to `infra/` that reaches `master`. To roll back,
revert the change to `release.env`. A release that includes a database
migration may not be reversible, so check the
[database notes](../packages/boxie/docs/database.md) first.

Running scripts continue through a release. Open terminals end, because they
belong to the supervisor that is replaced.

## Set up a server

You need a fresh x86-64 server with Ubuntu 24.04, root access over SSH, at least
4 cores, 8 GB of memory and 75 GB of disk. No hardware virtualization is needed.
Publish a release first. Then, as root on the server:

```sh
apt-get update && apt-get install -y git
git clone https://github.com/di-rs/sanctuary.git /opt/sanctuary
bash /opt/sanctuary/infra/server/setup.sh
```

[setup.sh](server/setup.sh) installs Docker and a fixed gVisor release, and
stops if a sandbox does not start under gVisor. It turns on Docker's
`live-restore`, which keeps scripts running while Docker restarts. Then it
starts the update timer. Follow the first start:

```sh
journalctl -fu sanctuary-update
```

Boxie listens only on the server's own loopback address. Reach it from your
laptop through SSH:

```sh
ssh -N -L 8090:127.0.0.1:8090 root@SERVER
```

In a second terminal, read the credential once and run a script:

```sh
export BOXIE_URL=http://127.0.0.1:8090
BOXIE_TOKEN=$(ssh root@SERVER docker exec sanctuary-api-1 cat /state/consumer)
export BOXIE_TOKEN
uv run --package boxie boxie run steps.sh
```

## Operate the server

| Task | Command on the server |
| --- | --- |
| See the services | `docker compose -p sanctuary ps` |
| Read their logs | `docker compose -p sanctuary logs api supervisor` |
| Apply `master` now | `systemctl start sanctuary-update` |
| List running sandboxes | `docker ps --filter label=boxie.host=sanctuary` |

A reboot ends every running script. To avoid that, stop the timer and the API,
which stops new work, and wait until no sandbox is listed:

```sh
systemctl stop sanctuary-update.timer
docker compose -p sanctuary stop api
```

After the reboot, run `docker compose -p sanctuary start api`. The other services
and the timer start on their own.

To retire a server, stop the timer and the services, then remove the sandboxes,
because scripts outlive the supervisor:

```sh
systemctl disable --now sanctuary-update.timer
docker compose -p sanctuary stop
docker ps -aq --filter label=boxie.host=sanctuary | xargs -r docker rm --force
```

`docker compose -p sanctuary down --volumes` then deletes the database, uploads
and credentials for good.

## What the services can reach

A setup container creates the installation's certificates and credentials on
the first start. Each service mounts only its own part of them, and none mounts
the key that signs certificates.

- Only the API publishes a port, on loopback. The other services share an
  internal network with no route out.
- Boxie and Temporal have separate PostgreSQL logins. Neither can open the
  other's database.
- Only the supervisor has the Docker socket, which is equivalent to root on the
  host.
- Docker's data directory holds the database, uploads, credentials and the
  output of running scripts. Protect and dispose of it accordingly.

Certificates are valid for ten years and are not rotated. The
[threat model](../docs/thread-model.md) covers the boundaries in full.

[Boxie documentation](../packages/boxie/README.md#documentation)
