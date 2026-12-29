#!/bin/bash
# Prepare a fresh Ubuntu 24.04 server. Run once as root. Repeating it is safe.
# With --restore, bring back an old server's installation from its backup.
set -euo pipefail
# The gVisor repository keeps one distribution per release, so upgrades are deliberate.
gvisor=20261223
root=/opt/sanctuary

[[ $(id -u) == 0 ]] || { echo 'Run this as root.' >&2; exit 1; }
# shellcheck source=/dev/null
. /etc/os-release
[[ $ID == ubuntu && $VERSION_ID == 24.04 && $(uname -m) == x86_64 ]] \
    || { echo 'This needs Ubuntu 24.04 on x86-64.' >&2; exit 1; }

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y ca-certificates curl docker.io docker-compose-v2 git gnupg

curl --fail --silent --show-error --location --max-time 60 https://gvisor.dev/archive.key \
    | gpg --batch --yes --dearmor -o /usr/share/keyrings/gvisor-archive-keyring.gpg
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/gvisor-archive-keyring.gpg] https://storage.googleapis.com/gvisor/releases $gvisor main" \
    >/etc/apt/sources.list.d/gvisor.list
apt-get update
apt-get install -y runsc

# live-restore keeps jobs running while Docker itself restarts.
cat >/etc/docker/daemon.json <<'JSON'
{
  "live-restore": true,
  "log-driver": "local",
  "runtimes": {
    "runsc": {"path": "/usr/bin/runsc", "runtimeArgs": ["--platform=systrap", "--fdlimit=4096"]}
  }
}
JSON
systemctl enable docker
systemctl restart docker

echo 'Checking that a sandbox starts under gVisor.'
kernel=$(docker run --rm --runtime runsc --network none \
    ubuntu:24.04@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391 \
    cat /proc/version)
grep -q gvisor <<<"$kernel" || { echo 'The sandbox did not run under gVisor.' >&2; exit 1; }

if [[ ! -d $root ]]; then
    git clone --branch master https://github.com/di-rs/sanctuary.git "$root"
fi
if [[ ${1:-} == --restore ]]; then
    bash "$root/infra/server/setup-backups.sh" --restore
fi
install -m 644 "$root"/infra/server/sanctuary-update.{service,timer} /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now sanctuary-update.timer
echo 'Ready. Follow the first start with: journalctl -fu sanctuary-update'
