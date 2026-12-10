#!/usr/bin/env bash
set -euo pipefail
suite=$1 root=$2 kernel=$3 console=$4
timeout=$(command -v gtimeout || command -v timeout)
suite_bytes=$(wc -c < "$suite")
suite_mib=$((suite_bytes / 1048576 + 64))
guest_mib=$((suite_mib + 512))
boot="console=ttyAMA0 root=/dev/vda ro rootfstype=erofs panic=-1 quiet init=/bin/sh -- -c \"mount -t tmpfs -o size=${suite_mib}m tmpfs /mnt && tar -xf /dev/vdb -C /mnt && mount -o remount,ro /mnt && exec /bin/sh /mnt/guest.sh\""
"$timeout" "${LINUX_VM_TIMEOUT:-300}" qemu-system-aarch64 \
    -machine virt,accel=tcg -cpu max -smp 2 -m "$guest_mib" -nodefaults -nic none \
    -display none -monitor none -serial stdio -no-reboot \
    -drive "if=none,id=suites,format=raw,readonly=on,file=$suite" -device virtio-blk-device,drive=suites \
    -drive "if=none,id=rootfs,format=raw,readonly=on,file=$root" -device virtio-blk-device,drive=rootfs \
    -kernel "$kernel" -append "$boot" </dev/null | tee "$console"
if grep -q 'Kernel panic' "$console"; then exit 1; fi
tr -d '\r' < "$console" | grep -Fx SANCTUARY_VM_PASS
