#!/bin/bash
# Apply the release pinned on master when it changed or when the previous attempt failed.
# The images and infra/ come from the same commit, so their configuration always matches.
set -euo pipefail

# Bash reads a script as it runs, so finish parsing before the checkout replaces this file.
main() {
    cd "$(dirname "${BASH_SOURCE[0]}")/../.."
    local applied=.git/sanctuary-applied release=$PWD/.git/sanctuary-release.env wanted source
    git fetch --quiet origin master
    wanted=$(git rev-parse FETCH_HEAD:infra/release.env)
    if [[ -e $applied && $(<"$applied") == "$wanted" ]]; then return; fi
    git show FETCH_HEAD:infra/release.env >"$release"
    source=$(sed -n 's/^BOXIE_SOURCE=//p' "$release")
    [[ $source ]] || { echo 'infra/release.env names no release yet.' >&2; exit 1; }
    git merge-base --is-ancestor "$source" FETCH_HEAD \
        || { echo "BOXIE_SOURCE $source is not on master." >&2; exit 1; }
    # From here on nothing is known to be applied, so going back to the last release also works.
    rm -f "$applied"
    git checkout --quiet --detach "$source"
    SANCTUARY_RELEASE_FILE=$release bash infra/server/apply.sh "$wanted"
    echo "$wanted" >"$applied"
}

main
exit
