#!/usr/bin/env bash
set -euo pipefail

binaries=${1:?expected absolute directory of candidate binaries}
export LC_ALL=C TZ=UTC
for candidate in "$binaries"/*; do
    name=${candidate##*/}
    reference=/usr/bin/$name
    if [[ -f $candidate && -f $reference ]] &&
        { [[ $candidate -ef $reference ]] || cmp -s "$candidate" "$reference"; }; then
        echo "$name: candidate and reference must be independent" >&2
        exit 1
    fi
done
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
printf 'alpha\nbeta\nbeta\n' > lines
printf 'alpha\ngamma\n' > other

compare() {
    local name=$1 reference_status=0 candidate_status=0
    shift
    "/usr/bin/$name" "$@" < lines > reference.out 2> reference.err || reference_status=$?
    "$binaries/$name" "$@" < lines > candidate.out 2> candidate.err || candidate_status=$?
    printf 'Comparing %s %s\n' "$name" "$*"
    test "$reference_status" = "${expected_status:-0}"
    test "$reference_status" = "$candidate_status"
    cmp reference.out candidate.out
    cmp reference.err candidate.err
}

/usr/bin/cat --version
/usr/bin/grep --version
/usr/bin/find . -version
compare cat lines other
compare head -n 2
compare tail -n 1
compare uniq
compare grep beta
expected_status=1 compare grep absent
compare cut -c 1-3
compare comm lines other
compare ls lines
compare find lines
compare pwd
compare echo 'two words'
compare true
expected_status=1 compare false
compare basename /etc/example.txt .txt
compare dirname /etc/example.txt

for implementation in /usr/bin "$binaries"; do
    "$implementation/mkdir" scratch
    "$implementation/touch" scratch/input
    "$implementation/link" scratch/input scratch/alias
    test scratch/input -ef scratch/alias
    "$implementation/unlink" scratch/input
    test ! -e scratch/input
    test -f scratch/alias
    "$implementation/cp" lines scratch/data
    "$implementation/cp" -n other scratch/data
    cmp lines scratch/data
    "$implementation/ln" -s data scratch/pointer
    "$implementation/cp" -R scratch copy
    test "$(readlink copy/pointer)" = data
    cmp lines copy/pointer
    "$implementation/mv" copy/data copy/moved
    test ! -e copy/data
    cmp lines copy/moved
    "$implementation/truncate" -s 5 copy/moved
    printf alpha > expected
    cmp expected copy/moved
    printf 'ready\nready\nready\n' > expected
    writer_status=0
    timeout -k 1 5 "$implementation/yes" ready | head -n 3 > output || writer_status=$?
    test "$writer_status" = 141
    cmp expected output
    /usr/bin/rm -r copy
    /usr/bin/rm -r scratch
done
