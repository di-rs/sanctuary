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
behavior_packages=0
for suite in /mnt/packages/*; do
    name=${suite##*/}
    binary=/mnt/commands/$name
    total=$((total + 1))
    counts=$(cd "$suite" && SANCTUARY_CANDIDATE="$binary" /mnt/runner --coverage-counts)
    # The runner returns three whitespace-separated integer counts.
    read -r behavioral metadata native <<EOF
$counts
EOF
    if [ "$behavioral" -gt 0 ]; then behavior_packages=$((behavior_packages + 1)); fi
    echo "$name: $behavioral behavioral cases, $metadata metadata checks, $native declared native-only cases"
    (cd "$suite" && SANCTUARY_CANDIDATE="$binary" /mnt/runner --test-threads=1) || failed=1
    if [ -f /mnt/live-references ]; then
        /mnt/cli-testing --suite "$suite/tests/cases.toml" compare --host-references --candidate "$binary" || failed=1
    fi
done
/bin/bash /mnt/verify-gnu.sh /mnt/commands || failed=1
echo "Ran catalogs for $total packages; $behavior_packages included behavioral cases."
echo "Standalone native test binaries are outside this guest run."
test "$total" -gt 0 && test "$failed" = 0
