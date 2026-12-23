#!/bin/sh
# Create one installation's certificates, credentials and configuration in its private volume.
# Each service mounts only its own directory. The CA key is mounted by no service.
set -eu
umask 077
state=/state
consumer=local

issue() {
    name=$1
    directory=$2
    usage=$3
    openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj "/CN=$name" \
        -keyout "$directory/$name.key" -out "$state/ca/$name.csr" 2>/dev/null
    printf 'basicConstraints=critical,CA:FALSE\nsubjectAltName=DNS:%s\nextendedKeyUsage=%s\n' \
        "$name" "$usage" >"$state/ca/$name.ext"
    openssl x509 -req -sha256 -days 3650 -in "$state/ca/$name.csr" -CA "$state/ca/ca.pem" \
        -CAkey "$state/ca/ca.key" -set_serial "0x$(openssl rand -hex 16)" \
        -extfile "$state/ca/$name.ext" -out "$directory/$name.pem" 2>/dev/null
    cp "$state/ca/ca.pem" "$directory/ca.pem"
    rm "$state/ca/$name.csr" "$state/ca/$name.ext"
}

dsn() {
    printf 'host=postgres dbname=boxie user=boxie password=%s sslmode=disable' \
        "$(cat "$state/postgres/boxie")"
}

if [ -e "$state/ready" ] && [ ! -d "$state/ca" ]; then
    echo 'This installation predates the current layout. Remove it first; on a laptop use: sdev boxie down' >&2
    exit 1
fi
if [ ! -e "$state/ready" ]; then
    # An interrupted first start left nothing in use, so begin again.
    rm -rf "${state:?}"/*
    for directory in ca postgres temporal api supervisor; do mkdir "$state/$directory"; done
    openssl req -new -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -sha256 -days 3650 \
        -subj "/CN=boxie" -keyout "$state/ca/ca.key" -out "$state/ca/ca.pem" 2>/dev/null
    issue temporal "$state/temporal" serverAuth,clientAuth
    issue api "$state/api" clientAuth
    issue supervisor "$state/supervisor" clientAuth
    for role in admin boxie temporal; do openssl rand -hex 24 >"$state/postgres/$role"; done
    cp "$state/postgres/temporal" "$state/temporal/password"
    openssl rand -hex 24 >"$state/supervisor/supervisor-token"
    cp "$state/supervisor/supervisor-token" "$state/api/"
    openssl rand -hex 24 >"$state/api/consumer"
    dsn >"$state/api/dsn"
    dsn >"$state/supervisor/dsn"
    cat /proc/sys/kernel/random/uuid >"$state/ca/installation"
    touch "$state/ready"
fi

identity=$(printf '{"installation_id":"%s","host_id":"%s"}' \
    "$(cat "$state/ca/installation")" "${BOXIE_HOST_ID:?}")
lifecycle() {
    printf '{"postgres_dsn_file":"/state/dsn","temporal_address":"temporal:7233","temporal_server_name":"temporal","temporal_ca_file":"/state/ca.pem","temporal_cert_file":"/state/%s.pem","temporal_key_file":"/state/%s.key"}' "$1" "$1"
}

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
  "lifecycle": $(lifecycle supervisor)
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
  "lifecycle": $(lifecycle api),
  "job_policy": {"profile_grants": {"$consumer": ["shell"]}}
}
JSON
chown -R 999:999 "$state/postgres"
chown -R 1000:1000 "$state/temporal"
chown -R 10001:10001 "$state/api"
