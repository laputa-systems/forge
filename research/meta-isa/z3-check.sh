#!/bin/sh
# Check the R1 SMT models: each positive model must be unsat (the negation of
# the claim has no model) and each *_wrong.smt2 negative control must be sat.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
Z3=${Z3:-$ROOT/.work/z3/root/usr/bin/z3}
LD_LIBRARY_PATH=$ROOT/.work/z3/root/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
export LD_LIBRARY_PATH
dir=$ROOT/research/meta-isa/smt
fail=0
for f in "$dir"/*.smt2; do
    base=$(basename "$f")
    case $base in
        *_wrong.smt2) want=sat ;;
        *) want=unsat ;;
    esac
    got=$(cd "$ROOT" && "$Z3" "$f")
    if [ "$got" != "$want" ]; then
        echo "$base: want $want, got $got"
        fail=1
    else
        echo "$base: $got"
    fi
done
exit $fail
