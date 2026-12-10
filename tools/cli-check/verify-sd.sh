#!/bin/sh
# Exercise the four catalog invocations that require the pinned upstream interface.
set -eu
binary=$1
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
check() {
    input=$1 expected=$2
    shift 2
    printf '%b' "$input" | "$binary" "$@" > "$tmp/out"
    printf '%b' "$expected" > "$tmp/expected"
    cmp "$tmp/expected" "$tmp/out"
}
# Fixed-string mode preserves capture syntax and backslashes literally.
# shellcheck disable=SC2016
check '[x] xx [x]\n' '$1\\n xx $1\\n\n' -F '[x]' '$1\n'
check 'aaa\naaa\n' 'zaa\nzaa\n' -n 1 a z
check 'a\nb\na\nb\n' 'ok\nok\n' -A 'a\nb' ok
check 'aaa\naaa\n' 'zaa\naaa\n' -A -n 1 a z
