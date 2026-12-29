# Run Boxie on a laptop, in CI or on a server

[compose.yml](compose.yml) starts Boxie with everything it needs: the API, the
supervisor and PostgreSQL. Laptops, CI and the server all use this
one file. They differ in where the images come from.

| Where | How it starts | Images |
| --- | --- | --- |
| Laptop or CI | `uv run --locked sdev boxie up` | Built from the checkout |
| Server | A timer runs [update.sh](server/update.sh) every five minutes | Pinned in [release.env](release.env) |

To try it on your machine, follow
[Run a script as a durable job](../packages/boxie/docs/run-a-script.md).

No server is running yet. Until [backups](#back-up-the-server) are on, do not keep
anything on a server that you cannot lose. The public Playground is not part of this
setup.

## Publish a release

1. Run **Publish Boxie images** from GitHub Actions on `master`. It builds the
   three images, pushes them to GitHub's container registry and prints their
   digests in the run summary.
2. The first time, open each new package on GitHub and make it public. The
   server has no registry credentials.
3. Copy the four lines into [release.env](release.env) and merge that change.

The server acts only when `release.env` changes on `master`. It takes the rest of
`infra/` from `BOXIE_SOURCE`, the commit its images were built from, so other
changes here wait for the next release. To roll back, revert the change to
`release.env`. A release that includes a database
migration may not be reversible, so check the
[database notes](../packages/boxie/docs/database.md) first.

Running scripts and open terminals continue through a release. A terminal's client
disconnects while the supervisor is replaced and can then reconnect. Terminals
that were opened before Boxie supported this end at the next release, and rolling
back to a release without that support ends every open terminal.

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

## Back up the server

You need a private bucket in S3-compatible storage, such as Cloudflare R2, and an access
key that can read and write only that bucket. As root on the server:

```sh
bash /opt/sanctuary/infra/server/setup-backups.sh
```

It asks for the bucket and the key, creates a password that encrypts every copy, and turns
the copies on. **Store the printed password somewhere other than the server.** Without it
nobody can read the backups.

| What | How often | How |
| --- | --- | --- |
| Database, uploads and credentials | Every five minutes | [backup.sh](server/backup.sh), started by a timer |
| [Saved boxes](../packages/boxie/docs/configuration.md#back-up-saved-boxes) | Usually within a minute after a run | The `box-backup` service |

Losing the server therefore loses up to about five minutes of records, everything that
scripts and terminals were doing at that moment, and changes to a box since its last copy.
A box is not copied while something runs in it. The storage keeps an hour of five-minute copies, a day of hourly ones and two weeks
of daily ones.

`systemctl status sanctuary-backup` shows the last copy. It fails when the storage fails or
when a saved box has no recent copy, and lists the boxes. To be told, set
`BACKUP_HEARTBEAT_URL` in `/etc/sanctuary/backup/settings` to an address from a monitoring
service that alerts you when calls stop. The server calls it after each good copy.

## Restore

First make sure the old server is off. Two servers must never write to the same backup.
On a new server, as root:

```sh
apt-get update && apt-get install -y git
git clone https://github.com/di-rs/sanctuary.git /opt/sanctuary
bash /opt/sanctuary/infra/server/setup.sh --restore
```

It asks for the bucket, its key and the password you stored. Then it installs the current
release, brings back the newest copy and starts Boxie. Follow it with
`journalctl -fu sanctuary-update`. Until the restore succeeds, Boxie does not start and
nothing is copied. The timer tries again every five minutes.

Scripts that were waiting or running at the time of the copy do not run again. They end as
"outcome unknown", because the old server may have finished them. A script submitted after
the copy is unknown to the new server, so submitting it again runs it again.

The restore stops when a box has no copy: its first run had not ended, or it was deleted
after the last copy of the database. To start without such boxes, run
`touch /etc/sanctuary/backup/skip-failed-boxes`, and delete them through the API afterwards.

To go back to the backup on the same server, first remove everything as described under
[Operate the server](#operate-the-server), up to and including `down --volumes`. Then run
`setup.sh --restore`.

A [drill](tests/restore-drill.sh) loses a whole installation and restores it in CI. Do it
once on a real server before you rely on it.

## Operate the server

| Task | Command on the server |
| --- | --- |
| See the services | `docker compose -p sanctuary ps` |
| Read their logs | `docker compose -p sanctuary logs api supervisor` |
| Check for a release now | `systemctl start sanctuary-update` |
| Apply the same release again | `rm /opt/sanctuary/.git/sanctuary-applied`, then the command above |
| List running sandboxes | `docker ps --filter label=boxie.host=sanctuary` |

Boxie runs at most eight sandboxes at once. To change that, add a line such as
`BOXIE_CAPACITY=12` to [release.env](release.env). The
[capacity notes](../packages/boxie/docs/configuration.md#capacity) say how much memory
each one needs.

A release does not touch Docker's settings, gVisor or the timer's own unit files.
Run `bash /opt/sanctuary/infra/server/setup.sh` again after a release that changes
[server/](server). Running scripts and open terminals continue through it.

If PostgreSQL is killed in the first seconds of the very first start, it may never
become healthy. Nothing is stored at that point, so run
`docker compose -p sanctuary down --volumes` and apply the release again.

A reboot ends every running script and open terminal. To avoid that, stop the timer and the API,
which stops new work, and wait until no sandbox is listed:

```sh
systemctl stop sanctuary-update.timer
docker compose -p sanctuary stop api
```

After the reboot, run `docker compose -p sanctuary start api`. The other services
and the timer start on their own.

To retire a server, stop the timer and the services, then remove the sandboxes,
because scripts and open terminals outlive the supervisor, and the saved boxes' volumes:

```sh
systemctl disable --now sanctuary-update.timer
systemctl disable --now sanctuary-backup.timer  # only if backups are on
docker compose -p sanctuary stop
docker ps -aq --filter label=boxie.host=sanctuary | xargs -r docker rm --force
docker volume ls -q --filter label=boxie.host=sanctuary | xargs -r docker volume rm
```

`docker compose -p sanctuary down --volumes` then deletes the database, uploads,
saved boxes and credentials for good. Backups in other storage stay there.

## What the services can reach

A setup container creates the installation's credentials on the first start. Each
service mounts only its own part of them.

- Only the API publishes a port, on loopback. The other services share an
  internal network with no route out.
- Boxie's PostgreSQL login is not an administrator and can open only its own database.
- Only the supervisor has the Docker socket, which is equivalent to root on the
  host.
- The `box-backup` service reaches the internet to store its copies. It sees only the
  boxes and its own login, which can use only the box records.
- The storage keys and the backup password are in `/etc/sanctuary/backup`, readable by root.
- The supervisor attaches [saved boxes](../packages/boxie/docs/boxes.md) to the
  host's loop devices, so it may create and open those device files.
- Docker's data directory holds the database, uploads, saved boxes, credentials and
  the output of running scripts. Protect and dispose of it accordingly. Terminal output
  stays in the sandbox's memory.

The
[threat model](../docs/thread-model.md) covers the boundaries in full.

[Boxie documentation](../packages/boxie/README.md#documentation)
