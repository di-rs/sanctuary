#!/usr/bin/env bash
set -euo pipefail
timeout=$(command -v gtimeout || command -v timeout)
boot='console=ttyAMA0 root=/dev/vda ro rootfstype=erofs panic=-1 quiet init=/bin/sh -- -c "mount -t iso9660 -o ro /dev/vdb /mnt && exec /bin/sh /mnt/guest.sh"'
"$timeout" "${LINUX_VM_TIMEOUT:-300}" qemu-system-aarch64 \
    -machine virt,accel=tcg -cpu max -smp 2 -m 768 -nodefaults -nic none \
    -display none -monitor none -serial stdio -no-reboot \
    -drive "if=none,id=suites,format=raw,readonly=on,file=$1" -device virtio-blk-device,drive=suites \
    -drive "if=none,id=rootfs,format=raw,readonly=on,file=$2" -device virtio-blk-device,drive=rootfs \
    -kernel "$3" -append "$boot" </dev/null | tee "$4"
if grep -q 'Kernel panic' "$4"; then exit 1; fi
tr -d '\r' < "$4" | grep -Fx SANCTUARY_VM_PASS
