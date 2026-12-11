# Release operations

Run production actions from the protected `master` branch in the GitHub Actions tab. Each action writes one desired revision to private R2. The host applies projects in dependency order, runs required schema jobs and records successful applications locally. A failed migration leaves the new revision pending for retry.

| Change | GitHub workflow |
| --- | --- |
| Production website and released CLI bundle | **Deploy Playground** |
| Boxie API, supervisor and sandbox image | **Deploy Boxie** |
| PostgreSQL, Temporal, observability or edge | **Deploy Sanctuary services**, then select the component |
| Issue, rotate or revoke a gateway credential | **Manage Playground service keys** |

For a rollback, select the same component and enter the full 40-character commit of a previously published release in **rollback**. Leave it empty to build the selected protected commit. Schema changes survive an image rollback. Confirm that the older binary can read the new schema before choosing a rollback, especially across PostgreSQL major versions.

## PR previews

An open, ready PR from a branch in this repository gets a preview when its complete merge-base diff touches a CLI, its shared utilities, or workspace build inputs. The default-branch workflow reconciles PR events and checks all open PRs every six hours. Drafting or closing a PR, or reverting its last CLI change, requests removal. The host revokes the key, removes the public route, drains Boxie resources and removes that preview's database. Preview keys expire after 24 hours if the publisher stops renewing them.

Open **Sanctuary / Playground** on the PR commit for the verified preview URL. The status appears after the public gateway serves that commit. The Actions run summary also contains the expected address. A PR with a failing build can keep serving its prior working revision until the existing lease expires. Production code and each preview have independent configuration and database identities. [Command catalogs](../../tools/cli-playground/docs/previews.md)

## Service keys

Enter `playground` for production or `pr-42` for a preview in **Manage Playground service keys**. **rotate** gives the existing deployment a fresh key and retires its predecessor. **revoke** blocks new Boxie authorizations. **issue** enables a revoked deployment again. Gateways read their protected credential file on new requests. Rotation and revocation take effect when the host applies the request. Previously authorized open connections follow the service's normal connection and sandbox lifetime.

If a key request fails, check `journalctl -u sanctuary-sync` for the consumer name. The host continues processing other consumers and retries the failed request on its next poll. It only acts on requests for active deployments.

## Backups and recovery

At 03:15 UTC the backup timer runs a logical dump of PostgreSQL roles and all databases, compresses it, encrypts it with `age` and uploads the ciphertext to the private backup bucket under `postgres/`. A successful upload updates the backup timestamp metric. Choose a retention policy for that bucket. The decryption identity belongs to the operator.

### Restore a populated installation

1. Prepare a marker file under the original artifact owner. For an optional noninteractive checksum job, configure the test consumer’s command and profile grant and run it once. The stock host supplies an interactive shell profile. Record a recovery point that covers SQL and files together. For a planned drill, stop admissions, let accepted work settle, then stop the writers, including Temporal. Keep PostgreSQL running for the dump. Record the backup object name, the filesystem snapshot ID, an existing artifact's owner, ID and file checksum, and a completed workflow's ID and run ID outside the host.
2. Save the matching Boxie data directory, including `artifacts/` and `execution.json` when present. Preserve `installation-id`, the host ID, service credentials and TLS material in protected storage. For Playground, include the matching gateway databases and the host's `instances/`, `keys/` and `key-receipts/` directories. Keep the decryption identity separately. Fence the former owner before the replacement can start application services.
3. Keep the replacement private throughout restore and validation. Block the edge connector's **outbound** connection to the production Cloudflare Tunnel, or withhold the production tunnel token. Enrollment starts `sanctuary-sync.timer` and `sanctuary-backup.timer` immediately. Defer that step. On an already enrolled replacement, disable and stop both timers and stop any running `sanctuary-sync.service` and `sanctuary-backup.service`. Keep scheduled writes to the production backup bucket disabled during a drill.
4. Use the original `SANCTUARY_SITE` and `SANCTUARY_STATE`. Restore the matching protected files with their ownership and modes, including the PostgreSQL admin password file at `secrets/postgres/admin` under that state directory. Leave `applied/` empty on a fresh Docker host so the controller creates each service. Old applied-release records can cause it to skip startup.

From the protected checkout for the backed-up PostgreSQL release, use its database image and Compose project. The replacement's `${STATE}/postgres/data` directory must be empty. The [PostgreSQL manifest](../services/compose.postgres.yml) binds that host directory to `/var/lib/postgresql`. An override should set only `POSTGRES_USER` to a bootstrap superuser absent from the source, such as `recovery_admin`.

```yaml
# /secure/recovery-postgres.yml
services:
  db:
    environment:
      POSTGRES_USER: recovery_admin
```

In Bash, load the replacement's operator settings, download the matching ciphertext, and start only PostgreSQL. Verify the bind mount before streaming the dump. Keep the temporary superuser connected while the dump recreates the source roles.

```sh
set -euo pipefail
export SITE="${SANCTUARY_SITE:-sanctuary}" STATE="${SANCTUARY_STATE:-/var/lib/sanctuary}"
if ! docker network inspect "$SITE-database" >/dev/null 2>&1; then
  docker network create --internal "$SITE-database"
fi
pg=(docker compose --project-name "$SITE-postgres" -f infra/services/compose.postgres.yml)
bootstrap=("${pg[@]}" -f /secure/recovery-postgres.yml)
"${bootstrap[@]}" up -d --wait db
db="$SITE-postgres-db-1"
mount_info='{{range .Mounts}}{{if eq .Destination "/var/lib/postgresql"}}{{.Type}} {{.Source}}{{end}}{{end}}'
test "$(docker inspect --format "$mount_info" "$db")" = "bind $STATE/postgres/data"
age --decrypt --identity /secure/backup-identity backup.sql.gz.age \
  | gzip -dc | docker exec -i "$db" psql -X -v ON_ERROR_STOP=1 -U recovery_admin -d postgres
```

After a successful restore, verify access as the restored `postgres` superuser and disable the temporary login. Stop and remove the bootstrap container before the normal Compose service opens the same data directory. Compare database owners and application row counts with the recovery point after this handoff.

```sh
docker exec "$db" psql -X -v ON_ERROR_STOP=1 -U postgres -d postgres \
  -c 'ALTER ROLE recovery_admin NOLOGIN'
"${bootstrap[@]}" stop db
"${bootstrap[@]}" rm -f db
"${pg[@]}" up -d --wait db
test "$(docker inspect --format "$mount_info" "$db")" = "bind $STATE/postgres/data"
```

Keep the production tunnel blocked while starting the protected application releases for private validation. Check the saved Temporal run's result, event history and visibility through the authenticated service.

As the original artifact owner, create a fresh interactive sandbox with the saved artifact ID and a new idempotency key. From its terminal, run `/usr/bin/sha256sum /opt/artifact/FILE` on the saved file and compare the full checksum. If the installation has the preconfigured test job grant, repeat the checksum through a fresh job submission. Open a new Playground session and execute a bundled CLI. Restore normal timers and production tunnel access only at the intended cutover. [Boxie consumer API](../../packages/boxie/docs/consumer-api.md)

Restarting a supervisor ends its PTYs. Sandbox workspace files live in tmpfs. Database and artifact recovery cannot resume those shells. [Boxie execution](../../packages/boxie/docs/execution.md) · [Artifact verification example](../../docs/ideas/check-restored-upload.md)

For an empty installation, publish the protected services and CLI bundles to a fresh state directory. For a recovery from retained state, account separately for any job effects after the backup point before authorizing a repeat. [Job recovery](../../packages/boxie/docs/execution.md#noninteractive-job-recovery)

### Isolated recovery rehearsal

On December 11, 2026, two ARM64 Linux guests on one machine ran PostgreSQL 19.0, Temporal 1.32.2 and Boxie's migrations from `8407ab5e`. The fixture contained one published Boxie artifact and a completed Temporal workflow. Its recovery point was 20:47:25 UTC. The backup script encrypted the SQL dump with `age`. A test transport copied the ciphertext off the guest alongside a separately encrypted file snapshot. The decryption identity stayed with the operator until restore.

After the source VM powered off, a fresh guest started with an empty Docker daemon. In 49 seconds from guest launch, the replacement restored the `boxie`, `temporal` and `temporal_visibility` databases and their owners. Temporal returned the saved result, its 11-event history and the visibility entry. A new workflow used Boxie's artifact store to resolve the original owner's artifact ID and read the same file checksum and installation UUID. This elapsed time measures one small fixture with locally available images. A separate PostgreSQL 19 handoff retained the cluster identifier, restored row and `postgres` login when the normal container reopened the same bind mount. The temporary login was disabled.

An injected upload failure preserved the last successful backup timestamp. The [alert rule fixtures](../services/monitoring/rules-test.yml) check missing, overdue and renewed timestamps. Production R2 access, delivery of an alert, reconciliation of in-flight jobs, and a new gVisor sandbox and Playground terminal still need an operator drill on the supported x86-64 Linux host. [Enrollment and setup](setup.md)

### Host diagnostics

Use the Hetzner console for emergency diagnostics. `systemctl status sanctuary-sync.timer sanctuary-backup.timer` shows scheduling. `journalctl -u sanctuary-sync -u sanctuary-backup` identifies the component awaiting a successful operation. The host keeps its applied release records under `/var/lib/sanctuary/applied`.
