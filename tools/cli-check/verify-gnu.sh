#!/usr/bin/env bash
set -euo pipefail

binaries=$(cd "${1:?expected candidate binary directory}" && pwd -P)
references=$(cd "${2:-/usr/bin}" && pwd -P)
packages=$(cd buildins && pwd -P)
export LC_ALL=C TZ=UTC SANCTUARY_LOG_LEVEL=off
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd -P "$work"
printf 'alpha\nbeta\nbeta\n' > lines
printf 'alpha\ngamma\n' > other

candidate() {
    local name=$1
    if [[ ! -f "$packages/$name/Cargo.toml" ]]; then name+=r; fi
    printf '%s/%s\n' "$binaries" "$name"
}

compare() {
    local name=$1 expected=$2 reference_status=0 candidate_status=0 binary
    shift 2
    binary=$(candidate "$name")
    if [[ "$references/$name" -ef "$binary" ]]; then
        echo "Candidate and reference share an executable: $name" >&2
        return 1
    fi
    printf 'Comparing %s %s\n' "$name" "$*"
    "$references/timeout" 10 "$references/$name" "$@" < lines > reference.out 2> reference.err || reference_status=$?
    "$references/timeout" 10 "$binary" "$@" < lines > candidate.out 2> candidate.err || candidate_status=$?
    if [[ $reference_status != "$expected" || $candidate_status != "$expected" ]]; then
        echo "$name expected status $expected, reference returned $reference_status, candidate returned $candidate_status" >&2
        cat reference.err candidate.err >&2
        return 1
    fi
    cmp reference.out candidate.out
    cmp reference.err candidate.err
}

compare cat 0 lines other
compare head 0 -n 2
compare tail 0 -n 1 lines
compare uniq 0
compare grep 0 beta
compare cut 0 -c 1-3
compare comm 0 lines other
compare ls 0 lines
compare find 0 lines
compare pwd 0
compare echo 0 'two words'
compare true 0
compare false 1

mkdir reference-tree candidate-tree
for tree in reference-tree candidate-tree; do
    (
        cd "$tree"
        umask 0022
        mkdir_bin="$references/mkdir"
        touch_bin="$references/touch"
        if [[ $tree == candidate-tree ]]; then
            mkdir_bin=$(candidate mkdir)
            touch_bin=$(candidate touch)
            [[ ! "$mkdir_bin" -ef "$references/mkdir" && ! "$touch_bin" -ef "$references/touch" ]]
        fi
        "$references/timeout" 10 "$mkdir_bin" scratch
        "$references/timeout" 10 "$touch_bin" scratch/input
        test -f scratch/input
        "$references/stat" -c '%n %F %a' scratch scratch/input
    ) > "$tree.out" 2> "$tree.err"
done
cmp reference-tree.out candidate-tree.out
cmp reference-tree.err candidate-tree.err
diff -r reference-tree candidate-tree
