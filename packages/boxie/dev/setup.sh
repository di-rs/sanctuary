#!/bin/sh
# Create one local stack's certificates, credentials and configuration in its private volume.
set -eu
umask 077
state=/state
consumer=local

issue() {
    openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj "/CN=$1" \
        -keyout "$state/tls/$1.key" -out "$state/tls/$1.csr" 2>/dev/null
    printf 'subjectAltName=DNS:%s\nextendedKeyUsage=serverAuth,clientAuth\n' "$1" >"$state/tls/$1.ext"
    openssl x509 -req -sha256 -days 3650 -in "$state/tls/$1.csr" -CA "$state/tls/ca.pem" \
        -CAkey "$state/tls/ca.key" -set_serial "0x$(openssl rand -hex 16)" \
        -extfile "$state/tls/$1.ext" -out "$state/tls/$1.pem" 2>/dev/null
}

if [ ! -e "$state/ready" ]; then
    mkdir -p "$state/tls"
    openssl req -new -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -sha256 -days 3650 \
        -subj "/CN=boxie-local" -keyout "$state/tls/ca.key" -out "$state/tls/ca.pem" 2>/dev/null
    issue temporal
    issue boxie
    for secret in postgres supervisor consumer; do openssl rand -hex 24 >"$state/$secret"; done
    printf 'host=postgres dbname=boxie user=postgres password=%s sslmode=disable' \
        "$(cat "$state/postgres")" >"$state/dsn"
    cat /proc/sys/kernel/random/uuid >"$state/installation"
    # The Temporal image runs as its own user and shares nothing else in this volume.
    mkdir -p "$state/temporal"
    cp "$state/tls/ca.pem" "$state/tls/temporal.pem" "$state/tls/temporal.key" \
        "$state/postgres" "$state/temporal/"
    chown -R 1000:1000 "$state/temporal"
    chmod 711 "$state"
    touch "$state/ready"
fi

identity=$(printf '{"installation_id":"%s","host_id":"%s"}' "$(cat "$state/installation")" "${BOXIE_HOST_ID:?}")
lifecycle='{"postgres_dsn_file":"/state/dsn","temporal_address":"temporal:7233","temporal_server_name":"temporal","temporal_ca_file":"/state/tls/ca.pem","temporal_cert_file":"/state/tls/boxie.pem","temporal_key_file":"/state/tls/boxie.key"}'

cat >"$state/profiles.json" <<JSON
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
cat >"$state/supervisor.json" <<JSON
{
  "data_dir": "${BOXIE_DATA_DIR:?}",
  "credential_file": "/state/supervisor",
  "profiles_file": "/state/profiles.json",
  "bind_host": "0.0.0.0",
  "container_runtime": "${BOXIE_RUNTIME:?}",
  "identity": $identity,
  "lifecycle": $lifecycle
}
JSON
cat >"$state/api.json" <<JSON
{
  "release": "local",
  "consumer_credential_files": {"$consumer": "/state/consumer"},
  "supervisor_credential_file": "/state/supervisor",
  "supervisor_url": "http://supervisor:8091",
  "bind_host": "0.0.0.0",
  "identity": $identity,
  "lifecycle": $lifecycle,
  "job_policy": {"profile_grants": {"$consumer": ["shell"]}}
}
JSON
