#!/bin/sh
# In an isolated Linux guest start two snctry_worker processes and copy
# /proc/PID/stat and /proc/PID/cmdline together, preserving their raw bytes.
# ps owns the full capture. Both packages retain local inputs for standalone tests.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd -P)
for package in ps pgrep; do
    (cd "$root/buildins/$package/tests/inputs/snapshot" && shasum -a 256 -c "$root/tools/cli-check/worker-captures.sha256")
done
