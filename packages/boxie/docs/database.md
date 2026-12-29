# PostgreSQL for Boxie

PostgreSQL stores Boxie's sandbox state, results and pending commands. Boxie uses a
non-superuser login. Only the provisioning credential is a PostgreSQL administrator.

## Start a fresh database

The [Compose file](../../../infra/compose.yml) runs one cluster. [databases.sh](../../../infra/stack/databases.sh) runs on every start, before the application migrations, and creates the login and database if they are missing.

## Apply Boxie migrations

Using the installed Boxie environment and its private DSN file:

```sh
python -m boxie.persistence.migrate --dsn-file /run/secrets/boxie-dsn
```

Migration sources live in `packages/boxie/alembic/`, alongside `alembic.ini`, and
are included in the installed package. From the repository root, use
`uv run --package boxie python -m boxie.persistence.migrate --dsn-file /etc/boxie/postgres-dsn.secret`.

Migration `0002_command_outbox` preserves pending start/stop commands and removes
obsolete observation commands and dispatcher leases. Its predecessor is undeployed;
incompatible live workflows need a separately reviewed drain or versioned cutover.

Run one migration job before starting updated Boxie processes. API startup does
not migrate. See
[schema and retention](#boxie-schema-and-retention) for development migrations, cleanup rules,
and artifact reconciliation.

## Preserve data

The cluster is stored in the `database` volume. On a server, [turn on backups](../../../infra/README.md#back-up-the-server). PostgreSQL keeps each major version's data in its own directory, so changing the major version of the image starts an empty cluster and leaves the old data unused on disk. Take a dump and test restoring it before a major PostgreSQL upgrade, and use a fresh cluster with a tested upgrade or dump-and-restore procedure.

## Boxie schema and retention

Application tables are mapped SQLModel records. Each operation owns an async
session and transaction; PostgreSQL still enforces constraints, row locks and
advisory locks. Psycopg is the SQLAlchemy driver, with no separate driver pool.
The Compose file manages the PostgreSQL role and database.

For development, review Alembic's generated Python revision before applying it:

```sh
BOXIE_POSTGRES_DSN_FILE=/path/to/development-dsn uv run --package boxie alembic \
  -c packages/boxie/alembic.ini revision --autogenerate -m "Describe schema change"
BOXIE_POSTGRES_DSN_FILE=/path/to/development-dsn uv run --package boxie alembic \
  -c packages/boxie/alembic.ini check
```

Use Alembic schema operations and SQLAlchemy expressions in revisions; do not
introduce SQL strings. Revisions and the environment are packaged in the Boxie
wheel so the explicit upgrade command also works outside the checkout.

## Retention and ownership

Completed sandbox IDs and idempotency keys remain available for **seven days
after confirmed physical cleanup**. After that window a key may be accepted as a
new request. Delivered outbox records remain for seven days after delivery.
`PostgresLifecycle.purge_retained()` removes these records in dependency order.
It never removes pending cleanup, live slots/references, or undelivered commands.
Artifact retirement tombstones remain; a retired UUID cannot be resurrected.

Job IDs, consumer-scoped keys, request hashes and terminal outcomes remain in
`jobs` after lifecycle cleanup and result expiry. The API enforces the seven-day
result window on reads. The retention sweep deletes expired `job_results` bytes
even if lifecycle bookkeeping is still retained. Protect that table and database
backups as consumer output. Once any job is admitted, PostgreSQL refuses to
downgrade past `0007_job_recovery`. The check also protects receipts whose
output and sandbox metadata have expired. Keep the schema when rolling back
application code.

Apply migrations through `0008_job_output_budget`, then upgrade the supervisor
before enabling the job API. The migration accounts for already admitted jobs
at their pinned output limit and for committed results at their stored byte
count. A lower budget blocks new jobs until enough bytes are available.

Apply migrations through `0011_job_files` before starting a supervisor that saves
job files. The files are stored in `job_results` and share the output reservation
and the seven-day window. The previous release can run against the migrated
schema. Downgrading past this revision drops the saved files
and releases the budget they held.

Apply migrations through `0012_boxes` before starting an API or supervisor that
offers [saved boxes](boxes.md). The record of a deleted box remains for seven days
after its files are gone, and its key can then be used again. The previous release
can run against the migrated schema. Before returning to it, let every job finish and
stop every run in a box: its supervisor removes the containers of running jobs, does
not start while its journal holds a run in a box, and never releases that box.
Downgrading past this revision forgets every box and leaves
its files in the supervisor's data directory.

Apply migrations through `0013_dry_runs` before starting an API or supervisor that
offers dry runs. Upgrade the supervisor before the API. An older supervisor rejects a
dry run instead of running it in the box. Downgrading past this revision drops
the recorded changes and releases the budget they held.

Apply migrations through `0014_capacity` before starting a supervisor with a `capacity`
above 8. This is also the first release without Temporal. PostgreSQL already holds every
unfinished sandbox, so scripts and terminals that are running during the upgrade
continue. Going back is different: the previous release has no workflow for work accepted
since.

A configuration that you wrote yourself needs two changes: remove `lifecycle` from the API
and supervisor files, and add `postgres_dsn_file` to the API file. The Compose setup does
this for you. An explicit `per_consumer_slots` of 8 used to mean no limit and is now a limit
of 8.

To return to the previous release, stop the API and wait until
`docker ps -a --filter label=boxie.host` lists no sandbox and `capacity_slots` has no
`sandbox_id`. Stop the supervisor, then downgrade with the current image:

```sh
python -m boxie.persistence.migrate --dsn-file /etc/boxie/postgres-dsn.secret --downgrade 0013_dry_runs
```

Apply migrations through `0015_box_backups` before starting an API, supervisor or box backup
process of this release. Downgrading past this revision forgets which boxes have a copy. The
copies stay in the storage, and each box is copied again after the next upgrade. The older
release does not remove the copies of boxes deleted meanwhile. To remove them, run
`restic forget --tag box=ID --unsafe-allow-remove-all` for each.

An installation first created with this release has no Temporal certificates or databases,
so the previous release cannot run it.

An installation that ran Temporal keeps the `temporal` and `temporal_visibility`
databases. Nothing uses them. Once you no longer plan to go back, remove them:

```sql
DROP DATABASE temporal;
DROP DATABASE temporal_visibility;
DROP ROLE temporal;
```

The Compose state volume also keeps the old certificates and passwords in `ca` and
`temporal`. Remove both directories at the same time.

## Artifact storage and collection

Apply migrations through `0010_artifact_orphan_retry` with the old supervisor stopped,
then start the upgraded supervisor with the same artifact root. On startup it
records expanded file sizes for indexed objects from before the migration. A
missing legacy object retains a conservative 512 MiB charge until collection
or until startup can measure its restored files.
Abandoned directories from before the migration count against installation
capacity until collected. Their consumer identity is unavailable.

The supervisor reserves capacity in PostgreSQL before staging the ZIP. It syncs
complete files under the storage UUID before the transaction that replaces the
staging reservation with the retained object. If publication is interrupted,
PostgreSQL still records either the retained object or its staging reservation.
After the one-hour grace period, `collect_orphans()` can remove abandoned upload
bytes and release the reservation. If deletion fails, the reservation stays
charged. The collector can process other uploads and retry the failed one
after one minute, including after a supervisor restart. The retired artifact
collector waits for sandbox references and releases capacity after deletion
and directory sync.
Run collection on the sole owning supervisor with PostgreSQL available.

To roll back, stop the supervisor and keep the migrated database and artifact
root together. The old supervisor can read the existing artifact metadata and
files. It serves uploads without enforcing quotas. Restarting the upgraded
supervisor inventories retained files and old staging directories again.
