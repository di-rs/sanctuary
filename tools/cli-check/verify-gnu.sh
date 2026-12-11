#!/usr/bin/env bash
set -euo pipefail

binaries=$(cd "${1:?expected candidate binary directory}" && pwd -P)
references=$(cd "${2:-/usr/bin}" && pwd -P)
export LC_ALL=C TZ=UTC SANCTUARY_LOG_LEVEL=off
for candidate in "$binaries"/*; do
    name=${candidate##*/}
    reference=$references/$name
    if [[ -f $candidate && -f $reference ]] &&
        { [[ $candidate -ef $reference ]] || cmp -s "$candidate" "$reference"; }; then
        echo "Candidate and reference share an executable: $name" >&2
        exit 1
    fi
done
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd -P "$work"
printf 'alpha\nbeta\nbeta\n' > lines
printf 'alpha\ngamma\n' > other

compare() {
    local name=$1 expected=$2 reference_status=0 candidate_status=0
    shift 2
    printf 'Comparing %s %s\n' "$name" "$*"
    "$references/timeout" 10 "$references/$name" "$@" < lines > reference.out 2> reference.err || reference_status=$?
    "$references/timeout" 10 "$binaries/$name" "$@" < lines > candidate.out 2> candidate.err || candidate_status=$?
    if [[ $reference_status != "$expected" || $candidate_status != "$expected" ]]; then
        echo "$name expected status $expected, reference returned $reference_status, candidate returned $candidate_status" >&2
        cat reference.err candidate.err >&2
        return 1
    fi
    cmp reference.out candidate.out
    cmp reference.err candidate.err
}

if [[ $references == /usr/bin ]]; then
    "$references/cat" --version
    "$references/grep" --version
    "$references/find" . -version
fi
compare cat 0 lines other
compare head 0 -n 2
compare tail 0 -n 1 lines
compare uniq 0
compare grep 0 beta
compare grep 1 absent
compare cut 0 -c 1-3
compare comm 0 lines other
compare ls 0 lines
compare find 0 lines
compare pwd 0
compare echo 0 'two words'
compare true 0
compare false 1
compare basename 0 /etc/example.txt .txt
compare dirname 0 /etc/example.txt

mkdir reference-tree candidate-tree
for tree in reference-tree candidate-tree; do
    (
        cd "$tree"
        umask 0022
        if [[ $tree == reference-tree ]]; then
            mkdir_bin="$references/mkdir"
            touch_bin="$references/touch"
        else
            mkdir_bin="$binaries/mkdir"
            touch_bin="$binaries/touch"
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

colliding_operands() (
    local program=$1 tree=$2 status=0
    umask 0022
    mkdir -p "$tree/first" "$tree/second"
    cd "$tree"
    printf 'first\000bytes' > first/name
    printf 'second' > second/name
    printf 'later' > second/late
    chmod 640 first/name
    chmod 600 second/late
    "$references/timeout" 10 "$program" first/name second/name second/late . > "../$tree.out" 2> "../$tree.err" || status=$?
    if [[ $status != 1 || -s ../$tree.out ]] || ! grep -Fq './name' "../$tree.err"; then
        echo "$program: expected a collision at ./name, empty stdout and status 1; received $status" >&2
        cat "../$tree.err" >&2
        return 1
    fi
    "$references/find" . -type f -exec "$references/stat" -c '%n %a' {} + | sort
)

for name in cp mv; do
    printf 'Comparing %s source and destination trees after a collision\n' "$name"
    colliding_operands "$references/$name" "$name-reference" > "$name-reference.modes"
    colliding_operands "$binaries/$name" "$name-candidate" > "$name-candidate.modes"
    diff -ru "$name-reference" "$name-candidate"
    diff -u "$name-reference.modes" "$name-candidate.modes"
done

for implementation in "$references" "$binaries"; do
    "$implementation/mkdir" scratch
    "$implementation/touch" scratch/input
    "$implementation/link" scratch/input scratch/alias
    test scratch/input -ef scratch/alias
    "$implementation/unlink" scratch/input
    test ! -e scratch/input
    test -f scratch/alias
    "$references/cp" lines scratch/source
    "$references/cp" other scratch/destination
    "$references/ln" scratch/source scratch/original-source
    "$references/ln" scratch/destination scratch/original-destination
    link_status=0
    "$implementation/ln" scratch/source scratch/destination > output 2> error || link_status=$?
    test "$link_status" = 1
    test ! -s output
    grep -Fq 'File exists' error
    if [[ -L scratch/destination || ! scratch/destination -ef scratch/original-destination ]]; then
        echo 'ln replaced an existing destination without -f' >&2
        exit 1
    fi
    cmp other scratch/destination
    "$implementation/ln" -f scratch/source scratch/destination
    [[ ! -L scratch/source && scratch/source -ef scratch/original-source ]]
    if [[ -L scratch/destination || ! scratch/destination -ef scratch/source ]]; then
        echo 'ln -f did not create a hard link to the source' >&2
        exit 1
    fi
    cmp lines scratch/source
    cmp other scratch/original-destination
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
    "$references/timeout" -k 1 5 "$implementation/yes" ready | head -n 3 > output || writer_status=$?
    test "$writer_status" = 141
    cmp expected output
    "$references/rm" -r copy
    "$references/rm" -r scratch
done
