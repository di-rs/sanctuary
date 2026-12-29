#!/bin/bash
# Ask where backups go and turn them on. Run once as root, after setup.sh.
# With --restore, bring an old installation back instead. setup.sh --restore does that on a new server.
set -euo pipefail
config=/etc/sanctuary/backup
root=/opt/sanctuary
restore=
if [[ ${1:-} == --restore ]]; then restore=1; fi

[[ $(id -u) == 0 ]] || { echo 'Run this as root.' >&2; exit 1; }
if [[ $restore ]] && docker volume inspect sanctuary_database >/dev/null 2>&1; then
    echo 'This server already has an installation. See "Restore" in infra/README.md.' >&2
    exit 1
fi
umask 077
mkdir -p "$config"
if [[ ! -e $config/settings ]]; then
    read -rp 'Storage address, such as https://ACCOUNT.r2.cloudflarestorage.com/BUCKET: ' address
    read -rp 'Access key ID: ' key
    read -rsp 'Secret access key (hidden): ' secret
    echo
    [[ $address == https://*/* && $key && $secret ]] || { echo 'All three are needed.' >&2; exit 1; }
    if [[ $restore ]]; then
        read -rsp 'Backup password of the old server (hidden): ' password
        echo
        [[ $password ]] || { echo 'Nothing can be restored without it.' >&2; exit 1; }
    else
        password=$(openssl rand -hex 32)
    fi
    printf '%s\n' "$password" >"$config/password"
    printf '[default]\naws_access_key_id = %s\naws_secret_access_key = %s\n' "$key" "$secret" >"$config/storage"
    printf 'BACKUP_REPOSITORY=%q\n# Optional: an address to call after each good backup, to be told when they stop.\nBACKUP_HEARTBEAT_URL=\n' \
        "s3:${address%/}" >"$config/settings"
fi
if [[ $restore ]]; then
    touch "$config/restore"
fi

if [[ ! $restore ]]; then
    set -a
    # shellcheck source=/dev/null
    . "$config/settings"
    set +a
    image=$(docker inspect --format '{{.Config.Image}}' sanctuary-supervisor-1)
    run_restic() {
        docker run --rm --entrypoint restic --volume "$config:/run/backup:ro" \
            --env "RESTIC_REPOSITORY=$BACKUP_REPOSITORY/server" \
            --env RESTIC_PASSWORD_FILE=/run/backup/password \
            --env AWS_SHARED_CREDENTIALS_FILE=/run/backup/storage --env AWS_DEFAULT_REGION=auto \
            "$image" --quiet --no-cache "$@"
    }
    status=0
    run_restic cat config >/dev/null || status=$?
    # restic reports a repository that does not exist yet with 10.
    if [[ $status == 10 ]]; then run_restic init; elif [[ $status != 0 ]]; then exit "$status"; fi
    echo
    echo 'Keep this password somewhere other than this server. Without it the backups cannot be read:'
    cat "$config/password"
    echo
fi
install -m 644 "$root"/infra/server/sanctuary-backup.{service,timer} /etc/systemd/system/
systemctl daemon-reload
# Apply the current release again, now with these settings.
rm -f "$root/.git/sanctuary-applied"
if [[ ! $restore ]]; then systemctl start sanctuary-update; fi
systemctl enable --now sanctuary-backup.timer
