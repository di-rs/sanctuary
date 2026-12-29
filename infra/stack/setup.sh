#!/bin/sh
# Create one installation's credentials and configuration in its private volume.
# Each service mounts only its own directory.
set -eu
umask 077
state=/state
consumer=local

dsn() {
    printf 'host=postgres dbname=boxie user=boxie password=%s sslmode=disable' \
        "$(cat "$state/postgres/boxie")"
}

# Installations made while Boxie used Temporal kept this next to its certificates.
if [ -e "$state/ca/installation" ] && [ ! -e "$state/installation" ]; then
    cp "$state/ca/installation" "$state/installation.tmp"
    mv "$state/installation.tmp" "$state/installation"
fi
if [ -e "$state/ready" ] && [ ! -e "$state/installation" ]; then
    echo 'This installation predates the current layout. Remove it first; on a laptop use: sdev boxie down' >&2
    exit 1
fi
if [ ! -e "$state/ready" ]; then
    # An interrupted first start left nothing in use, so begin again.
    rm -rf "${state:?}"/*
    for directory in postgres api supervisor; do mkdir "$state/$directory"; done
    for role in admin boxie; do openssl rand -hex 24 >"$state/postgres/$role"; done
    openssl rand -hex 24 >"$state/supervisor/supervisor-token"
    cp "$state/supervisor/supervisor-token" "$state/api/"
    openssl rand -hex 24 >"$state/api/consumer"
    dsn >"$state/api/dsn"
    dsn >"$state/supervisor/dsn"
    cat /proc/sys/kernel/random/uuid >"$state/installation"
    touch "$state/ready"
fi

# Installations made before backups existed lack these.
if [ ! -e "$state/backup/dsn" ]; then
    mkdir -p "$state/backup"
    openssl rand -hex 24 >"$state/postgres/box_backup"
    printf 'host=postgres dbname=boxie user=box_backup password=%s sslmode=disable' \
        "$(cat "$state/postgres/box_backup")" >"$state/backup/dsn.tmp"
    mv "$state/backup/dsn.tmp" "$state/backup/dsn"
fi
# The copier mounts this directory alone, so it has to exist before the first box.
mkdir -p /data/boxes

identity=$(printf '{"installation_id":"%s","host_id":"%s"}' \
    "$(cat "$state/installation")" "${BOXIE_HOST_ID:?}")

cat >"$state/supervisor/profiles.json" <<JSON
{
  "default": {
    "image_digest": "${BOXIE_TERMINAL_IMAGE_ID:?}",
    "commands": [["/opt/boxie/shell.sh"]],
    "env": {"TERM": ["xterm-256color"]}
  },
  "shell": {
    "image_digest": "${BOXIE_JOB_IMAGE_ID:?}",
    "commands": [["/usr/local/bin/shish", "--bash", "--system-utilities", "/opt/artifact/run.sh"]]
  }
}
JSON
cat >"$state/supervisor/supervisor.json" <<JSON
{
  "data_dir": "${BOXIE_DATA_DIR:?}",
  "credential_file": "/state/supervisor-token",
  "profiles_file": "/state/profiles.json",
  "bind_host": "0.0.0.0",
  "container_runtime": "${BOXIE_RUNTIME:?}",
  "identity": $identity,
  "postgres_dsn_file": "/state/dsn",
  "capacity": ${BOXIE_CAPACITY:?}
}
JSON
cat >"$state/api/api.json" <<JSON
{
  "release": "${BOXIE_RELEASE:?}",
  "consumer_credential_files": {"$consumer": "/state/consumer"},
  "supervisor_credential_file": "/state/supervisor-token",
  "supervisor_url": "http://supervisor:8091",
  "bind_host": "0.0.0.0",
  "identity": $identity,
  "postgres_dsn_file": "/state/dsn",
  "job_policy": {"profile_grants": {"$consumer": ["shell"]}}
}
JSON
chown -R 999:999 "$state/postgres"
chown -R 10001:10001 "$state/api"
