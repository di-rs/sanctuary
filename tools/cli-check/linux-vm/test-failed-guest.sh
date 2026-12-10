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
echo SANCTUARY_EXPECTED_FAILURE
exit 1
GUEST
chmod +x "$work/stage/runner"
printf 'exit 0\n' > "$work/stage/verify-gnu.sh"
bsdtar --format=iso9660 -cf "$work/suites.iso" -C "$work/stage" .
cp -c "${LINUX_VM_ROOTFS:-$linuxkit/desktop.img}" "$work/root.erofs" 2>/dev/null ||
    cp "${LINUX_VM_ROOTFS:-$linuxkit/desktop.img}" "$work/root.erofs"
status=0
LINUX_VM_TIMEOUT=${LINUX_VM_TIMEOUT:-60} "$here/boot.sh" "$work/suites.iso" "$work/root.erofs"     "${LINUX_VM_KERNEL:-$linuxkit/kernel}" "$work/console" || status=$?
test "$status" = 1
tr -d '\r' < "$work/console" > "$work/lines"
grep -Fx SANCTUARY_EXPECTED_FAILURE "$work/lines"
if grep -Eq 'SANCTUARY_VM_PASS|Kernel panic' "$work/lines"; then exit 1; fi
