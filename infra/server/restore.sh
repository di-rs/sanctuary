#!/bin/bash
# Bring an installation back from its backup before its services start. apply.sh runs this while
# the restore marker exists. It can be repeated until it succeeds.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
project=$1
work=${SANCTUARY_BACKUP_WORK:-/var/lib/sanctuary/backup}
compose() { docker compose --project-name "$project" "$@"; }
sql() { compose exec -T postgres psql -Xq -v ON_ERROR_STOP=1 --username postgres "$@"; }

if [[ $(docker ps --quiet --filter "name=^$project-(api|supervisor|box-backup)-1$") ]]; then
    echo 'Boxie is running here, so its data was not replaced.' >&2
    exit 1
fi
umask 077
mkdir -p "$work/dump"
compose up --no-start --quiet-pull

echo 'Restoring credentials, uploads and the database dump.'
docker run --rm --network bridge --entrypoint restic --read-only --tmpfs /tmp --tmpfs /backup \
    --cap-drop ALL --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER \
    --security-opt no-new-privileges \
    --env "RESTIC_REPOSITORY=$BACKUP_REPOSITORY/server" \
    --env RESTIC_PASSWORD_FILE=/run/backup/password \
    --env AWS_SHARED_CREDENTIALS_FILE=/run/backup/storage \
    --env "AWS_DEFAULT_REGION=${BACKUP_REGION:-auto}" \
    --volume "$BACKUP_CONFIG:/run/backup:ro" --volume "$work/dump:/backup/dump" \
    --volume "${project}_state:/backup/state" --volume "${project}_data:/backup/data" \
    "$BOXIE_IMAGE" --quiet --no-lock --no-cache restore latest --host "$project" --target /

echo 'Restoring the database.'
compose up --detach --wait postgres
sql --dbname postgres --command 'DROP DATABASE IF EXISTS boxie WITH (FORCE)'
compose run --rm databases
# box-backup-access grants its login again, so the dump's own grants are not needed.
compose exec -T postgres pg_restore --username postgres --dbname boxie --no-privileges \
    --exit-on-error --single-transaction <"$work/dump/boxie"
compose run --rm migrate
# Work that had not started at the time of the dump may have run since, so it must not run again.
# Started work without its container ends as "outcome unknown".
sql --dbname boxie <<'SQL'
UPDATE jobs SET state = 'starting' WHERE state = 'queued';
UPDATE sandboxes SET provisioning_outcome = 'ready' WHERE cleaned_at IS NULL AND provisioning_outcome IS NULL;
SQL
compose run --rm box-backup-access

echo 'Restoring saved boxes.'
if ! compose run --rm --no-deps box-backup restore; then
    if [[ ! -e $BACKUP_CONFIG/skip-failed-boxes ]]; then
        echo "Some boxes were not restored, so Boxie was not started. The next attempt tries again." >&2
        echo "To start without them: touch $BACKUP_CONFIG/skip-failed-boxes" >&2
        exit 1
    fi
fi
rm -f "$BACKUP_CONFIG/skip-failed-boxes"
rm "$BACKUP_CONFIG/restore"
