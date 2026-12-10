#!/usr/bin/env bash
set -euo pipefail

repo=$(cd "$(dirname "$0")/../../.." && pwd -P)
cd "$repo"
linuxkit=${LINUXKIT_ROOT:-/Applications/Docker.app/Contents/Resources/linuxkit}
kernel=${LINUX_VM_KERNEL:-$linuxkit/kernel}
image=${LINUX_VM_ROOTFS:-$linuxkit/desktop.img}
target=${LINUX_VM_TARGET:-aarch64-unknown-linux-gnu}
case "$target" in
    aarch64-unknown-linux-gnu|aarch64-unknown-linux-musl) ;;
    *) echo "Unsupported ARM64 Linux target: $target" >&2; exit 1 ;;
esac
build=${CARGO_TARGET_DIR:-$repo/target}
mkdir -p "$build"
build=$(cd "$build" && pwd -P)
if [[ ! -r $kernel || ! -r $image ]]; then
    echo 'A readable ARM64 kernel and EROFS root image are required.' >&2
    exit 1
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
stage=$work/suite
mkdir -p "$stage/commands" "$stage/packages"
packages=()
for crate in "$repo"/buildins/*; do
    [[ -f $crate/Cargo.toml ]] || continue
    packages+=(-p "path+file://$crate")
done
cargo build --locked --release --target "$target" --target-dir "$build" "${packages[@]}" --bins "$@"
cargo build --locked --release --target "$target" --target-dir "$build" -p cli-testing --bin cli-testing --example installed-catalog "$@"
release=$build/$target/release
cp "$release/examples/installed-catalog" "$stage/runner"
cp "$release/cli-testing" "$stage/cli-testing"
cp tools/cli-check/linux-vm/guest.sh "$stage/guest.sh"
cp tools/cli-check/verify-gnu.sh "$stage/verify-gnu.sh"
if [[ ${LINUX_VM_REFERENCES:-0} = 1 ]]; then touch "$stage/live-references"; fi
for crate in "$repo"/buildins/*; do
    [[ -f $crate/Cargo.toml ]] || continue
    name=${crate##*/}
    cp "$release/$name" "$stage/commands/$name"
    mkdir "$stage/packages/$name"
    cp -R "$crate/tests" "$crate/README.md" "$crate/Cargo.toml" "$stage/packages/$name"
done
COPYFILE_DISABLE=1 bsdtar --format=pax -cf "$work/suites.tar" -C "$stage" .
cp -c "$image" "$work/root.erofs" 2>/dev/null || cp "$image" "$work/root.erofs"
tools/cli-check/linux-vm/boot.sh "$work/suites.tar" "$work/root.erofs" "$kernel" "$work/console.log"
