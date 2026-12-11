#!/usr/bin/env bash
# Boot one failing catalog and require a clean shutdown without a success marker.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
linuxkit=${LINUXKIT_ROOT:-/Applications/Docker.app/Contents/Resources/linuxkit}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/stage/packages/failing" "$work/stage/commands"
cp "$here/guest.sh" "$work/stage/guest.sh"
cat > "$work/stage/runner" <<'GUEST'
#!/bin/sh
test "$(id -u)" = 65532 || exit 2
if [ "$1" = --coverage-counts ]; then
    echo "1 0 0"
    exit 0
fi
echo SANCTUARY_EXPECTED_FAILURE
exit 1
GUEST
chmod +x "$work/stage/runner"
printf 'exit 0\n' > "$work/stage/verify-gnu.sh"
COPYFILE_DISABLE=1 bsdtar --format=pax -cf "$work/suites.tar" -C "$work/stage" .
image=${LINUX_VM_ROOTFS:-$linuxkit/desktop.img}
cp -c "$image" "$work/root.erofs" 2>/dev/null || cp "$image" "$work/root.erofs"
status=0
LINUX_VM_TIMEOUT=${LINUX_VM_TIMEOUT:-60} "$here/boot.sh" "$work/suites.tar" \
    "$work/root.erofs" "${LINUX_VM_KERNEL:-$linuxkit/kernel}" \
    "$work/console" || status=$?
test "$status" = 1
tr -d '\r' < "$work/console" > "$work/lines"
grep -Fx SANCTUARY_EXPECTED_FAILURE "$work/lines"
if grep -Eq 'SANCTUARY_VM_PASS|Kernel panic' "$work/lines"; then exit 1; fi
