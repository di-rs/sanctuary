#!/bin/bash
# Ask where backups go and turn them on. Run once as root, after setup.sh.
# With --restore, bring an old installation back instead. setup.sh --restore does that on a new server.
set -euo pipefail
config=/etc/sanctuary/backup
root=/opt/sanctuary
restore=
if [[ ${1:-} == --restore ]]; then restore=1; fi

[[ $(id -u) == 0 ]] || { echo 'Run this as root.' >&2; exit 1; }
umask 077
mkdir -p "$config"
if [[ $restore ]]; then
    # The marker shows that the volumes came from an unfinished restore.
    if [[ ! -e $config/restore ]] && docker volume inspect sanctuary_database >/dev/null 2>&1; then
        echo 'This server already has an installation. See "Restore" in infra/README.md.' >&2
        exit 1
    fi
    git -C "$root" fetch --quiet origin master
    release=$(git -C "$root" show FETCH_HEAD:infra/release.env)
    source=$(sed -n 's/^BOXIE_SOURCE=//p' <<<"$release")
    if ! git -C "$root" cat-file -e "$source:infra/server/restore.sh" 2>/dev/null; then
        echo 'The release pinned on master cannot restore backups.' >&2
        exit 1
    fi
    image=$(sed -n 's/^BOXIE_IMAGE=//p' <<<"$release")
    docker image inspect "$image" >/dev/null 2>&1 || docker pull --quiet "$image"
else
    image=$(docker inspect --format '{{.Config.Image}}' sanctuary-supervisor-1)
fi

# Answers count only once the storage accepted them, so a typo can be corrected by running this again.
candidate=$config
if [[ ! -e $config/settings ]]; then
    candidate=$config/new
    trap 'rm -rf "$config/new"' EXIT
    rm -rf "$candidate"
    mkdir "$candidate"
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
    printf '%s\n' "$password" >"$candidate/password"
    printf '[default]\naws_access_key_id = %s\naws_secret_access_key = %s\n' "$key" "$secret" >"$candidate/storage"
    printf 'BACKUP_REPOSITORY=%q\n# Optional: an address to call after each good backup, to be told when they stop.\nBACKUP_HEARTBEAT_URL=\n' \
        "s3:${address%/}" >"$candidate/settings"
fi
set -a
# shellcheck source=/dev/null
. "$candidate/settings"
set +a
run_restic() {
    docker run --rm --entrypoint restic --volume "$candidate:/run/backup:ro" \
        --env "RESTIC_REPOSITORY=$BACKUP_REPOSITORY/server" \
        --env RESTIC_PASSWORD_FILE=/run/backup/password \
        --env AWS_SHARED_CREDENTIALS_FILE=/run/backup/storage \
        --env "AWS_DEFAULT_REGION=${BACKUP_REGION:-auto}" \
        "$image" --quiet --no-cache "$@"
}
status=0
run_restic cat config --no-lock >/dev/null || status=$?
# restic reports a repository that does not exist yet with 10, and a wrong password with 12.
if [[ $status == 10 && $restore ]]; then
    echo 'There is no backup at this address.' >&2
elif [[ $status == 12 && ! $restore ]]; then
    echo 'This storage holds backups with another password. Use an empty bucket, or --restore.' >&2
fi
if [[ $status != 0 && ! ($status == 10 && ! $restore) ]]; then exit "$status"; fi
if [[ $candidate != "$config" ]]; then
    # The settings come last, because they turn the backups on.
    mv "$candidate/password" "$candidate/storage" "$config/"
    mv "$candidate/settings" "$config/"
    rmdir "$candidate"
    candidate=$config
fi
if [[ $status == 10 ]]; then run_restic init; fi

install -m 644 "$root"/infra/server/sanctuary-backup.{service,timer} /etc/systemd/system/
systemctl daemon-reload
if [[ $restore ]]; then
    rm -f "$config/skip-failed-boxes"
    touch "$config/restore"
else
    echo
    echo 'Keep this password somewhere other than this server. Without it the backups cannot be read:'
    cat "$config/password"
    echo
    # An update that is already running may have missed the settings, so let it finish first.
    systemctl start sanctuary-update
fi
# Apply the current release again, now with these settings.
rm -f "$root/.git/sanctuary-applied"
if [[ ! $restore ]]; then systemctl start sanctuary-update; fi
systemctl enable --now sanctuary-backup.timer
