#!/usr/bin/env bash
# Isolated compatibility probe, not a Cargo replacement. Uses only the fixture.
set -euo pipefail
: "${RUSTC:?absolute pinned rustc path required}" "${CARGO:?absolute pinned Cargo path required}"
cd -- "$(dirname -- "$0")"
root=$PWD
target=x86_64-unknown-linux-musl
host=$("$RUSTC" -vV | sed -n 's/^host: //p')
[[ "$host" == x86_64-unknown-linux-gnu ]]
export CARGO_HOME="$root/.cargo-home"
export CARGO_TARGET_DIR="$root/.oracle"
export RUSTC
unset RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
export CARGO_INCREMENTAL=0 FIXTURE_EXPECTED=43
lock=$(sha256sum Cargo.lock)
oracle() { "$CARGO" "$@" --frozen --target "$target" -j 2; }
# The graph is the planning oracle, not an executable command plan.
oracle build --unit-graph -Z unstable-options > graph.json
jq -e --arg t "$target" '
   .version == 1 and (.roots | length) == 1 and (.units | length) == 6 and
   ([.units[] | select(.target.name == "leaf") | [.platform, .features]]
      | sort) == [[null,["host"]],[$t,["target"]]] and
   ([.units[] | select(.target.kind == ["proc-macro"] and .platform == null)] | length) == 1 and
   ([.units[] | select(.mode == "run-custom-build" and .platform == $t)] | length) == 1
' graph.json > /dev/null
jq -c '[.units[] | [.target.name,.mode,.platform,.features,[.dependencies[].index]]]' graph.json
executor="$root/execute.sh"
direct() {
    env -i PATH=/usr/bin:/bin RUSTC="$RUSTC" HOST_TRIPLE="$host" TARGET_TRIPLE="$target" \
        EXPECTED="$FIXTURE_EXPECTED" "$executor" "$1" "$2"
}
compare() {
    local n=$1 room=$2
    export FIXTURE_EXPECTED="$n"
    oracle build
    oracle test
    direct "$room" positive
    "$CARGO_TARGET_DIR/$target/debug/rust-stack-fixture" > oracle.stdout
    "$room/program" > direct.stdout
    cmp oracle.stdout direct.stdout
    [[ $(cat direct.stdout) == "$n" ]]
    for binary in "$room/program" "$CARGO_TARGET_DIR/$target/debug/rust-stack-fixture"; do
        if readelf -l "$binary" | grep -F 'INTERP'; then exit 1; fi
        if readelf -d "$binary" | grep -F 'NEEDED'; then exit 1; fi
    done
    cmp "$room/script.stdout" script.expected
}
# Work on a fresh disposable copy; fail before replacing preexisting outputs.
[[ ! -e .direct-a && ! -e .direct-b && ! -e .direct-negative && $(cat input.txt) == 3 ]]
printf 'cargo:rerun-if-changed=input.txt\n' > script.expected
compare 43 .direct-a
cat .direct-a/program | sha256sum
# Rebuild changes the real generated output in both paths.
trap 'printf "3\n" > input.txt; mv -f -- src/main.original src/main.rs 2>/dev/null || true' EXIT
printf '7\n' > input.txt
compare 47 .direct-b
if cmp -s .direct-a/generated.rs .direct-b/generated.rs; then exit 1; fi
if cmp -s .direct-a/program .direct-b/program; then exit 1; fi
cat .direct-b/program | sha256sum
# Correct compilers must both reject ordinary illicit ownership use.
cp src/main.rs src/main.original
cat >> src/main.rs <<'BORROW'
fn rejected(value: String) {
    drop(value);
    println!("{value}");
}
BORROW
if oracle build > oracle.bad 2>&1; then echo 'Cargo accepted negative' >&2; exit 1; fi
if direct .direct-negative negative > direct.bad 2>&1; then echo 'direct accepted negative' >&2; exit 1; fi
grep -F 'error[E0382]' oracle.bad
grep -F 'error[E0382]' direct.bad
[[ ! -e .direct-negative/program && $(sha256sum Cargo.lock) == "$lock" ]]
printf 'PASS: 6 precise Cargo units, host/target split, static target; 2 positive and 1 negative in each arm\n'
