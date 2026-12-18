#!/bin/bash
# Actual root XSH GNU/LLVM recheck; no privileges or static/Forge equivalence claim.
set -euo pipefail
w=$1; results=$2
b=$(cd -- "$(dirname -- "$0")" && pwd -P)
mkdir -p "$results" "$w/xsh-probe"
test "$(git -C "$w/xsh" rev-parse HEAD)" = 72e987fc3f01e9fdc62b629a0389040da5b5db96
test -z "$(git -C "$w/xsh" status --porcelain)"
printf '%s  %s\n' e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0 "$w/xsh/Cargo.lock" | sha256sum -c -
cat > "$w/xsh-probe/rustc-wrapper" <<'SH'
#!/bin/sh
compiler=$1
shift
if [ "$1" = --crate-name ] && [ "$2" = xsh ]; then
    exec "$compiler" -Zunstable-options --jobs-frontend=1 --jobs-backend=1 \
        -Ztime-passes -Ztime-passes-format=json "$@"
fi
exec "$compiler" "$@"
SH
chmod +x "$w/xsh-probe/rustc-wrapper"
cd "$w/xsh"
export PATH="$w/tool/bin:/usr/bin:/bin" HOME="$w/home" CARGO_HOME="$w/cargo-home" RUSTC="$w/tool/bin/rustc"
cargo fetch --locked --target x86_64-unknown-linux-gnu > "$results/root-fetch.log" 2>&1
env -i PATH="$PATH" HOME="$HOME" LANG=C.UTF-8 CARGO_HOME="$CARGO_HOME" RUSTC="$RUSTC" \
    "$w/tool/bin/cargo" test --frozen --lib -p xsh -j1 -Zunstable-options --unit-graph > "$results/root-graph.json"
cmd=(env -i PATH="$PATH" HOME="$HOME" LANG=C.UTF-8 CARGO_HOME="$CARGO_HOME" RUSTC="$RUSTC"
     CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$w/xsh-probe/target" RUSTC_WRAPPER="$w/xsh-probe/rustc-wrapper"
     "$w/tool/bin/cargo" test --frozen --lib -p xsh -j1
     -Zsection-timings -Zmem-stats -Zbuild-analysis --config build.analysis.enabled=true)
measure() {
    local name=$1 budget=$2
    shift 2
    python3 -B "$b/measure_v4.py" --cwd "$w/xsh" --log "$results/$name.log" \
        --seconds "$budget" --interval .2 --cores 0 1 2 3 -- "$@" > "$results/$name.json"
}
measure xsh-root-compile 660 "${cmd[@]}" --no-run --timings -vv
measure xsh-root-exact 90 "${cmd[@]}" -- \
  runtime::eval::lowered_run::indexed_run::explicit_run::tests::scalar_calls_respect_the_same_logical_depth_as_frames --exact
grep -E 'test result: ok. 1 passed; 0 failed' "$results/xsh-root-exact.log"
if ! measure xsh-root-full 480 "${cmd[@]}" -- --test-threads=1; then
    grep -E '(^test .* FAILED|^test result:|^failures:)' "$results/xsh-root-full.log" | cut -c1-180 || :
fi
