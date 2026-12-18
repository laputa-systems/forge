#!/bin/bash
# Same pinned GNU host and Rust semantics; lighter diagnostics and a private on-disk target.
set -euo pipefail
w=$1; result=$2; dest=$3
b=$(cd -- "$(dirname -- "$0")" && pwd -P)
mkdir -p "$result"
test ! -e "$dest"
available() { df -Pk "$result" | awk 'NR==2 {print $4}'; }
if [ "$(available)" -lt 1150000 ]; then
    printf 'Less than 1.1GiB of private target-space headroom\n' >&2; exit 2
fi
test "$(git -C "$w/xsh" rev-parse HEAD)" = 72e987fc3f01e9fdc62b629a0389040da5b5db96
test -z "$(git -C "$w/xsh" status --porcelain)"
printf '%s  %s\n' e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0 "$w/xsh/Cargo.lock" | sha256sum -c -
cat > "$result/limit-rustc" <<'WRAP'
#!/bin/sh
compiler=$1; shift
if [ "$1" = --crate-name ] && [ "$2" = xsh ]; then
    exec "$compiler" -Zunstable-options --jobs-frontend=1 --jobs-backend=1 "$@"
fi
exec "$compiler" "$@"
WRAP
chmod +x "$result/limit-rustc"
envs=(env -i PATH="$w/tool/bin:/usr/bin:/bin" HOME="$w/home" LANG=C.UTF-8
      CARGO_HOME="$w/cargo-home" CARGO_TARGET_DIR="$dest" CARGO_INCREMENTAL=0
      RUSTC="$w/tool/bin/rustc" RUSTC_WRAPPER="$result/limit-rustc")
c=("$w/tool/bin/cargo")
testopts=(test --frozen --lib -p xsh -j1)
take() {
    local label=$1 seconds=$2
    shift 2
    python3 -B "$b/measure_v4.py" --cwd "$w/xsh" --log "$result/$label.log" --seconds "$seconds" \
        --interval .1 --cores 0 1 2 3 -- "${envs[@]}" "${c[@]}" "$@" > "$result/$label.json"
}
take check 420 check --frozen --lib -p xsh -j1
if [ "$(available)" -lt 500000 ]; then
    printf 'Insufficient private space after metadata check; do not start codegen\n' >&2; exit 2
fi
take compile 660 "${testopts[@]}" --no-run --timings
take focused 120 "${testopts[@]}" -- \
    runtime::eval::lowered_run::indexed_run::explicit_run::tests::scalar_calls_respect_the_same_logical_depth_as_frames --exact
grep -E 'test result: ok. 1 passed; 0 failed' "$result/focused.log"
if ! take full-lib 480 "${testopts[@]}" -- --test-threads=1; then
    grep -E '(^test .* FAILED|^test result:|^failures:)' "$result/full-lib.log" | cut -c1-180 || :
fi
