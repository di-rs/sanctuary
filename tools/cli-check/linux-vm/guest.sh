#!/bin/sh
set -eu
export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C TZ=UTC HOME=/tmp TMPDIR=/tmp
if [ "$(id -u)" = 0 ]; then
    mount -t proc proc /proc
    sleep infinity &
    waiter=$!
    trap 'echo o > /proc/sysrq-trigger; wait "$waiter"' EXIT
    mount -t sysfs sysfs /sys
    mount -t tmpfs -o mode=1777 tmpfs /tmp
    uname -srmo
    setpriv --reuid 65532 --regid 65532 --clear-groups /bin/sh /mnt/guest.sh
    echo SANCTUARY_VM_PASS
    exit 0
fi
failed=0
total=0
for suite in /mnt/packages/*; do
    name=${suite##*/}
    binary=/mnt/commands/$name
    total=$((total + 1))
    echo "Checking $name"
    (cd "$suite" && SANCTUARY_CANDIDATE="$binary" /mnt/runner --test-threads=1) || failed=1
    if [ -f /mnt/live-references ]; then
        /mnt/cli-testing --suite "$suite/tests/cases.toml" compare --host-references --candidate "$binary" || failed=1
    fi
done
/bin/bash /mnt/verify-gnu.sh /mnt/commands || failed=1
echo "Checked $total Linux CLI packages"
test "$total" -gt 0 && test "$failed" = 0
