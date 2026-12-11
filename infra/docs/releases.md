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

## Backups and recovery

At 03:15 UTC the backup timer runs a logical dump of PostgreSQL roles and all databases, compresses it, encrypts it with `age` and uploads the ciphertext to the private backup bucket under `postgres/`. A successful upload updates the backup timestamp metric. Choose a retention policy for that bucket. The decryption identity belongs to the operator.

### Restore a populated installation

1. Record a recovery point that covers SQL and files together. For a planned drill, stop admissions, let accepted work settle, then stop the writers, including Temporal. Keep PostgreSQL running for the dump. Record the backup object name, the filesystem snapshot ID, an existing artifact's owner, ID and file checksum, and a completed workflow's ID and run ID outside the host.
2. Save the matching Boxie data directory, including `artifacts/` and `execution.json` when present. Preserve the installation's `installation-id`, host ID, service credentials and TLS material using protected storage. Keep the decryption identity separately. Before starting a replacement supervisor, fence the former owner so it cannot resume work against the restored state.
3. On an isolated replacement, initialize an empty PostgreSQL cluster on the same major with a bootstrap superuser absent from the source, such as `recovery_admin`. This account stays connected while the dump recreates the source roles. Download the matching ciphertext from R2. Run the following in Bash with the off-host identity and the replacement container's name.

```sh
set -o pipefail
age --decrypt --identity /secure/backup-identity backup.sql.gz.age \
  | gzip -dc | docker exec -i recovery-postgres-db-1 \
    psql -X -v ON_ERROR_STOP=1 -U recovery_admin -d postgres
```

4. Restore the matching files with their ownership and modes before starting application services. On an empty Docker host, leave `applied/` empty so the controller creates each service from its protected release. Existing applied-release records can cause it to skip startup. Compare database owners and application row counts with the recovery point. Check the saved Temporal run's result, event history and visibility through the authenticated service.
5. Run a fresh job as the artifact owner and compare the checksum of a file from the existing upload with the saved checksum. Open a new Playground session and execute a bundled CLI before directing traffic to the replacement. Restarting a supervisor ends its PTYs. Sandbox workspace files live in tmpfs. Database and artifact recovery cannot resume those shells. [Boxie execution](../../packages/boxie/docs/execution.md) · [Artifact verification example](../../docs/ideas/check-restored-upload.md)

For an empty installation, publish the protected services and CLI bundles to a fresh state directory. For a recovery from retained state, account separately for any job effects after the backup point before authorizing a repeat. [Job recovery](../../packages/boxie/docs/execution.md#noninteractive-job-recovery)

### Isolated recovery rehearsal

On December 11, 2026, two ARM64 Linux guests on one machine ran PostgreSQL 19.0, Temporal 1.32.2 and Boxie's migrations from `8407ab5e`. The fixture contained one published Boxie artifact and a completed Temporal workflow. Its recovery point was 20:47:25 UTC. The backup script encrypted the SQL dump with `age`. A test transport copied the ciphertext off the guest alongside a separately encrypted file snapshot. The decryption identity stayed with the operator until restore.

After the source VM powered off, a fresh guest started with an empty Docker daemon. In 49 seconds from guest launch, the replacement restored the `boxie`, `temporal` and `temporal_visibility` databases and their owners. Temporal returned the saved result, its 11-event history and the visibility entry. A new workflow used Boxie's artifact store to resolve the original owner's artifact ID and read the same file checksum and installation UUID. This elapsed time measures one small fixture with locally available images.

An injected upload failure preserved the last successful backup timestamp. The [alert rule fixtures](../services/monitoring/rules-test.yml) check missing, overdue and renewed timestamps. Production R2 access, delivery of an alert, reconciliation of in-flight jobs, and a new gVisor sandbox and Playground terminal still need an operator drill on the supported x86-64 Linux host. [Enrollment and setup](setup.md)

### Host diagnostics

Use the Hetzner console for emergency diagnostics. `systemctl status sanctuary-sync.timer sanctuary-backup.timer` shows scheduling. `journalctl -u sanctuary-sync -u sanctuary-backup` identifies the component awaiting a successful operation. The host keeps its applied release records under `/var/lib/sanctuary/applied`.
