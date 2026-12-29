#!/bin/bash
# Copy PostgreSQL, uploads and credentials to the backup storage. A timer runs this every five
# minutes. The box-backup service copies saved boxes.
set -euo pipefail
project=${SANCTUARY_PROJECT:-sanctuary}
config=${SANCTUARY_BACKUP_CONFIG:-/etc/sanctuary/backup}
work=${SANCTUARY_BACKUP_WORK:-/var/lib/sanctuary/backup}

if [[ -e $config/restore ]]; then
    echo 'A restore has not finished, so there is nothing to copy yet.' >&2
    exit 1
fi
set -a
# shellcheck source=/dev/null
. "$config/settings"
set +a
umask 077
mkdir -p "$work/dump" "$work/cache"
image=$(docker inspect --format '{{.Config.Image}}' "$project-supervisor-1")

# Take the database first. Uploads that arrive later are unknown to it, and Boxie collects those.
docker exec "$project-postgres-1" pg_dump --username postgres --format custom --compress 0 boxie \
    >"$work/dump/boxie.tmp"
mv "$work/dump/boxie.tmp" "$work/dump/boxie"

run_restic() {
    docker run --rm --network bridge --hostname "$project" --entrypoint restic \
        --read-only --tmpfs /tmp --cap-drop ALL --cap-add DAC_READ_SEARCH \
        --security-opt no-new-privileges \
        --env "RESTIC_REPOSITORY=$BACKUP_REPOSITORY/server" \
        --env RESTIC_PASSWORD_FILE=/run/backup/password --env RESTIC_CACHE_DIR=/cache \
        --env AWS_SHARED_CREDENTIALS_FILE=/run/backup/storage \
        --env "AWS_DEFAULT_REGION=${BACKUP_REGION:-auto}" \
        --volume "$config:/run/backup:ro" --volume "$work/cache:/cache" \
        --volume "$work/dump:/backup/dump:ro" \
        --volume "${project}_state:/backup/state:ro" --volume "${project}_data:/backup/data:ro" \
        "$image" --quiet "$@"
}

# The execution journal describes containers on this host, so another host has no use for it.
for attempt in 1 2 3; do
    status=0
    run_restic backup --exclude /backup/data/boxes --exclude /backup/data/execution.json \
        --exclude /backup/data/owner.lock --exclude '/backup/data/**/.upload-*' /backup || status=$?
    case $status in
        0) break ;;
        3) echo 'A file changed during the copy.' >&2 ;;
        # Only this server writes here, one copy at a time, so a killed copy left the lock.
        11) run_restic unlock --remove-all ;;
        *) exit "$status" ;;
    esac
    [[ $attempt != 3 ]] || exit "$status"
done

if [[ -z $(find "$work/pruned" -mmin -1440 2>/dev/null) ]]; then
    run_restic unlock --remove-all
    run_restic forget --prune --keep-last 12 --keep-hourly 24 --keep-daily 14
    run_restic check
    touch "$work/pruned"
fi
# Fails when a saved box has no recent copy.
docker exec "$project-box-backup-1" boxie-box-backup --dsn-file=/state/dsn --boxes-dir=/boxes \
    "--repository=$BACKUP_REPOSITORY/boxes" --password-file=/run/backup/password \
    --credentials-file=/run/backup/storage list
if [[ ${BACKUP_HEARTBEAT_URL:-} ]]; then
    # The address is a secret, so it stays out of the process list.
    printf 'url = "%s"\n' "$BACKUP_HEARTBEAT_URL" \
        | curl --config - --fail --silent --show-error --max-time 30 --retry 3 --output /dev/null
fi
