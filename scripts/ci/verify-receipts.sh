#!/bin/sh
# Proves that every check of scripts/ci/checks.txt ran, and passed, exactly once
# for each target: the receipts of all jobs must hold exactly the listed checks.
#
# Usage: scripts/ci/verify-receipts.sh CHECKS RECEIPT_DIR TARGET...
#   TARGET  a target triple whose first field (x86_64, aarch64) selects checks.txt lines
set -eu

if [ $# -lt 3 ]; then
    echo "usage: $0 CHECKS RECEIPT_DIR TARGET..." >&2
    exit 2
fi
checks=$1
receipts=$2
shift 2

work=$(mktemp -d)
cleanup() { rm -rf "$work"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM

if ! [ -d "$receipts" ]; then
    echo "verify-receipts.sh: no receipt directory $receipts" >&2
    exit 1
fi
: >"$work/all"
for f in "$receipts"/*.txt; do
    if [ -f "$f" ]; then
        cat "$f" >>"$work/all"
    fi
done

bad=0
for target in "$@"; do
    arch=${target%%-*}
    : >"$work/expected"
    while read -r id line_arch _env; do
        case "$id" in '' | '#'*) continue ;; esac
        if [ "$line_arch" = all ] || [ "$line_arch" = "$arch" ]; then
            printf '%s\n' "$id" >>"$work/expected"
        fi
    done <"$checks"
    if ! [ -s "$work/expected" ]; then
        echo "verify-receipts.sh: $checks lists no check for $target" >&2
        bad=1
        continue
    fi
    LC_ALL=C sort "$work/expected" >"$work/expected.sorted"
    : >"$work/actual"
    while read -r t id; do
        if [ "$t" = "$target" ]; then
            printf '%s\n' "$id" >>"$work/actual"
        fi
    done <"$work/all"
    LC_ALL=C sort "$work/actual" >"$work/actual.sorted"
    uniq -d "$work/actual.sorted" >"$work/duplicate"
    LC_ALL=C comm -23 "$work/expected.sorted" "$work/actual.sorted" >"$work/missing"
    LC_ALL=C comm -13 "$work/expected.sorted" "$work/actual.sorted" | uniq >"$work/unexpected"
    for kind in missing duplicate unexpected; do
        if [ -s "$work/$kind" ]; then
            while read -r id; do
                echo "verify-receipts.sh: $target: $kind check $id" >&2
            done <"$work/$kind"
            bad=1
        fi
    done
    expected_count=$(wc -l <"$work/expected.sorted")
    actual_count=$(wc -l <"$work/actual.sorted")
    echo "verify-receipts.sh: $target: $((expected_count)) checks expected, $((actual_count)) passed"
done
if [ "$bad" != 0 ]; then
    exit 1
fi
echo "verify-receipts.sh: every check ran exactly once"
