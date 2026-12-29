#!/bin/bash
# Lose a whole installation and bring it back from its backup, with a local S3 server as storage.
# Pass the Boxie, job and terminal images. Needs Docker with gVisor, uv and root for backup.sh.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
storage_image=rclone/rclone:1.76.1@sha256:62dae32d3bf7a5d665b6bdb184ae8a154f94a4ef3481de0172d9f25768166134
work=$(mktemp -d)
export SANCTUARY_PROJECT=restore-drill SANCTUARY_RELEASE_FILE=$work/release.env BOXIE_PORT=18091
export SANCTUARY_BACKUP_CONFIG=$work/config SANCTUARY_BACKUP_WORK=$work/copies
printf 'BOXIE_IMAGE=%s\nBOXIE_JOB_IMAGE=%s\nBOXIE_TERMINAL_IMAGE=%s\n' "$1" "$2" "$3" >"$work/release.env"

remove_installation() {
    docker compose --project-name restore-drill --file infra/compose.yml --profile backup \
        down --volumes >/dev/null 2>&1 || true
    docker ps -aq --filter label=boxie.host=restore-drill | xargs -r docker rm --force >/dev/null
    docker volume ls -q --filter label=boxie.host=restore-drill | xargs -r docker volume rm >/dev/null
}
finish() {
    status=$?
    if [[ $status != 0 ]]; then docker compose --project-name restore-drill logs --tail 30 || true; fi
    remove_installation
    docker rm --force restore-drill-storage >/dev/null 2>&1 || true
    rm -rf "$work"
}
trap finish EXIT
query() { docker exec restore-drill-postgres-1 psql -U postgres -d boxie -Atqc "$1"; }
boxie() {
    BOXIE_URL=http://127.0.0.1:$BOXIE_PORT BOXIE_TOKEN=$(docker exec restore-drill-api-1 cat /state/consumer) \
        uv run --quiet --locked --package boxie boxie "$@"
}

# Containers reach the storage through the default bridge's address.
gateway=$(docker network inspect bridge --format '{{(index .IPAM.Config 0).Gateway}}')
docker run --detach --name restore-drill-storage --publish "$gateway:19001:9000" "$storage_image" \
    serve s3 /data --addr :9000 --auth-key drill-access-key,drill-secret-key --vfs-cache-mode writes >/dev/null
docker exec restore-drill-storage mkdir -p /data/bucket/server
umask 077
mkdir "$work/config"
echo "BACKUP_REPOSITORY=s3:http://$gateway:19001/bucket" >"$work/config/settings"
echo 'drill password' >"$work/config/password"
printf '[default]\naws_access_key_id = drill-access-key\naws_secret_access_key = drill-secret-key\n' \
    >"$work/config/storage"
docker run --rm --entrypoint restic --volume "$work/config:/run/backup:ro" \
    --env RESTIC_PASSWORD_FILE=/run/backup/password --env AWS_SHARED_CREDENTIALS_FILE=/run/backup/storage \
    --env "RESTIC_REPOSITORY=s3:http://$gateway:19001/bucket/server" "$1" --quiet init

bash infra/server/apply.sh first
box=$(boxie box create --megabytes 64 --key drill | tail -n 1)
echo 'echo line >> note; wc -l < note' >"$work/write.sh"
echo 'cat note' >"$work/read.sh"
echo 'sleep 600' >"$work/wait.sh"
boxie run --box "$box" --key write "$work/write.sh"
for _ in {1..60}; do
    copied=$(query 'SELECT backed_up_at IS NOT NULL FROM boxes')
    if [[ $copied == t ]]; then break; fi
    sleep 2
done
[[ $copied == t ]]
# Put a job back to the moment before it starts, as a copy taken then would show it.
queued=$(boxie run --detach "$work/wait.sh" | tail -n 1)
docker stop restore-drill-supervisor-1 >/dev/null
query "UPDATE jobs SET state = 'queued' WHERE id = '$queued'"
query "UPDATE sandboxes SET state = 'accepted', provisioning_outcome = NULL WHERE id = '$queued'"
bash infra/server/backup.sh
credential=$(docker exec restore-drill-api-1 cat /state/consumer)

echo 'Losing the installation.'
remove_installation
if docker volume inspect restore-drill_state >/dev/null 2>&1; then echo 'The data is still here.' >&2; exit 1; fi
rm -rf "$work/copies"
touch "$work/config/restore"
if bash infra/server/backup.sh; then echo 'A backup ran before the restore finished.' >&2; exit 1; fi
SECONDS=0
bash infra/server/apply.sh second
echo "Restored in $SECONDS seconds."

[[ $(docker exec restore-drill-api-1 cat /state/consumer) == "$credential" ]]
diff -u <(echo line) <(boxie run --box "$box" "$work/read.sh")
# The old submission still has its result, so it does not run again.
diff -u <(echo 1) <(boxie run --box "$box" --key write "$work/write.sh")
# The old server may have run this one after the copy, so it does not run here.
status=0
boxie wait "$queued" || status=$?
[[ $status == 125 && $(query "SELECT state FROM jobs WHERE id = '$queued'") == outcome_unknown ]]
[[ ! -e $work/config/restore ]]
bash infra/server/backup.sh
