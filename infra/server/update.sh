#!/bin/bash
# Follow master. Apply infra/ when it changed or when the previous attempt failed.
set -euo pipefail

# Bash reads a script as it runs, so finish parsing before the checkout replaces this file.
main() {
    cd "$(dirname "${BASH_SOURCE[0]}")/../.."
    local applied=.git/sanctuary-applied wanted
    git fetch --quiet origin master
    git checkout --quiet --detach FETCH_HEAD
    wanted=$(git rev-parse HEAD:infra)
    if [[ -e $applied && $(<"$applied") == "$wanted" ]]; then return; fi
    bash infra/server/apply.sh "$wanted"
    echo "$wanted" >"$applied"
}

main
exit
