#!/usr/bin/env bash
# One-host exploratory attribution; no cache reuse between the compared arms.
set -euo pipefail
: "${RUSTC:?}" "${CARGO:?}" "${CARGO_HOME:?}"
repo=$(realpath "$1")
out=$(realpath -m "$2")
cd -- "$repo"
[[ $(git rev-parse HEAD) == 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 ]]
[[ -z $(git status --porcelain --untracked-files=no) && ! -e "$out" ]]
mkdir -p "$out"
unset RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
export RUSTC
source_file=crates/kache-protocol/src/lib.rs
cp -- "$source_file" "$out/original.rs"
trap 'cat -- "$out/original.rs" > "$source_file"' EXIT
arguments=(test --lib --frozen -p kache-protocol --target x86_64-unknown-linux-musl -j 4)
TIMEFORMAT=$'%R\t%U\t%S'
printf 'arm\tscenario\tround\twall_s\tuser_s\tsystem_s\n' > "$out/results.tsv"
sample() {
    local arm=$1 kind=$2 round=$3 row="$out/$1-$2-$3"
    local -a envs=(CARGO_TARGET_DIR="$out/target-$arm")
    if [[ "$arm" == no_incremental ]]; then envs+=(CARGO_INCREMENTAL=0); else envs+=(CARGO_INCREMENTAL=1); fi
    { time env "${envs[@]}" "$CARGO" "${arguments[@]}" > "$row.log" 2>&1; } 2> "$row.time" || { cat "$row.log" >&2; exit 1; }
    grep -q 'test result: ok. 8 passed; 0 failed; 0 ignored' "$row.log"
    if [[ "$kind" == no_op ]]; then ! grep -q '^   Compiling ' "$row.log"; fi
    if [[ "$kind" == leaf_edit ]]; then grep -q '^   Compiling kache-protocol ' "$row.log"; fi
    printf '%s\t%s\t%s\t%s\n' "$arm" "$kind" "$round" "$(cat "$row.time")" | tee -a "$out/results.tsv"
}
sample no_incremental cold 0
sample incremental cold 0
for round in 1 2 3 4 5; do
    if ((round % 2)); then pair=(no_incremental incremental); else pair=(incremental no_incremental); fi
    for arm in "${pair[@]}"; do sample "$arm" no_op "$round"; done
    cat "$out/original.rs" > "$source_file"
    printf '\n// Research-only whitespace/comment edit %s.\n' "$round" >> "$source_file"
    for arm in "${pair[@]}"; do sample "$arm" leaf_edit "$round"; done
done
# Separate instrumented, cold selected crate build; not one of the timed pairs.
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$out/target-no_incremental" "$CARGO" rustc --lib --frozen \
    -p kache-protocol --target x86_64-unknown-linux-musl -j 4 -- \
    -Ztime-passes=yes -Ztime-passes-format=json > "$out/phases.log" 2>&1
