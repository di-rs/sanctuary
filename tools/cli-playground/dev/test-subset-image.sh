#!/usr/bin/env bash
# Verify both documented profiles through the executable installed in the runtime image.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
printf 'payload\n' > "$tmp/entry"
COPYFILE_DISABLE=1 tar -cf "$tmp/input.tar" -C "$tmp" entry
for profile in cli-dist dev; do
    args=()
    if [[ $profile == dev ]]; then args=(--build-arg CLI_PROFILE=dev); fi
    docker build -f "$repo/tools/cli-playground/dev/Dockerfile" --iidfile "$tmp/image" \
        --build-arg CLI_PACKAGES=tar "${args[@]}" "$repo"
    image=$(cat "$tmp/image")
    listing=$(docker run --rm -i --entrypoint /opt/artifact/tar "$image" -tf - < "$tmp/input.tar")
    [[ $listing == entry ]]
done
