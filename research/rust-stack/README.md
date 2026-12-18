# Closed Rust stack feasibility probes

Research only. Not included in the Forge workspace, CI or release.
Read the [preliminary verdict](../../docs/research/rust-stack-preliminary-verdict.md)
before extending these probes. The Bash drivers and Python standard-library
receipt parser are disposable research instrumentation, not fleet runtime
dependencies or proposed production interfaces.

## Exact local setup

Use a fresh private disposable Linux x86-64 workspace, no inherited credentials
in compiler environments, reviewed source only. Install an official GNU-host
Rustc/Cargo plus its matching GNU and musl std into a private prefix. This is a
valid LLVM executor-isolation control, not the fleet's musl-host Forge setup.
The checked official nightly manifest is
https://static.rust-lang.org/dist/2026-11-09/channel-rust-nightly.toml
(SHA-256 61ad7ceb52dafd0ef49bfe0a379259d2587039e840986021c49df008640e0d23);
the following archive SHA-256 values came from that verified manifest.

| Component (nightly, x86-64) | SHA-256 |
|---|---|
| rustc GNU | b81f26aaa2c30ffef13c586201c2123eb39069f3ffe32d9e44c0f281ed69d858 |
| Cargo GNU | e1ef4fe55261a52233900764007b5f62046afbbe7a441bf347654578f5e70c18 |
| rust-std GNU | c790651617e998ddde02f794efa86eab8bcc1f0a328028942c30c8e05da9d764 |
| rust-std musl | 365cba2a2125f2209f0489de27cfb6761f7f95a635206257ebfc8466b3d4c6b7 |

Install individual verified official tar.xz components under research
directory tool/. Verify rustc -vV commit 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
and Cargo -vV c07ac2c4d12237effc4b94f4543769b421790045. Host dependencies:
Git, Bash, jq, a GNU system C linker driver, binutils readelf, Python
for the real action receipt parser. Retain the exact linker as part of any
new comparison. In the observed host it was GCC 14.2 / Debian 13.

Fetch Kache 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 into private kache/
(lock SHA-256 363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b).
Fetch XSH 72e987fc3f01e9fdc62b629a0389040da5b5db96 into private xsh/
(lock SHA-256 e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0).
Both used their repo-declared fleet registry/mirror and locked checksums.
No release builds, network-warmed performance claims or toolchain repins.

Set absolute W to that isolated directory and P to the path of this experiment.
These commands read only reviewed source and write to that disposable checkout
or its private target roots. The real replay deliberately refuses its source or
lock variant and cannot be used as a general build runner.

```sh
export W=/absolute/disposable/rust-r0
export P=/absolute/forge/research/rust-stack
export PATH="$W/tool/bin:/usr/bin:/bin" CARGO="$W/tool/bin/cargo"
export CARGO_HOME="$W/cargo-home" RUSTC="$W/tool/bin/rustc"
unset RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
mkdir -p "$W/trace-home"

# Acquire the packages for the selected real Kache graph; setup is not timed.
cd "$W/kache"
CARGO_INCREMENTAL=0 "$CARGO" test --locked -p kache-protocol --lib \
  --target x86_64-unknown-linux-musl -j 4 --no-run --timings
"$CARGO" test --frozen -p kache-protocol --lib --target x86_64-unknown-linux-musl \
  -j 4 -Z unstable-options --unit-graph > "$W/kache-graph.json"
bash "$P/bench-kache.sh" "$W/kache" "$W/results"

# Save a private oracle receipt; never replay untrusted logs or archive them publicly.
env -i PATH="$PATH" HOME="$W/trace-home" CARGO_HOME="$CARGO_HOME" \
  CARGO_TARGET_DIR="$W/replay-target" CARGO_INCREMENTAL=0 RUSTC="$RUSTC" \
  "$CARGO" test -vv --frozen -p kache-protocol --lib \
  --target x86_64-unknown-linux-musl -j 1 > "$W/actions.vv" 2>&1
python3 "$P/replay-kache.py" "$W" > "$W/actual.json"

# Wrong graph schema should fail before any move or execution. Work on fresh
# private copies: the successful receiver above moves replay-target → replay-oracle
# and recreates replay-target from scratch. The raw evidence omits absolute temporary paths.
# For another cold replay, move the first fresh replay-target aside; restore
# oracle to replay-target; rerun with exactly the same source, paths, receipt.
# Compare the resulting JSON and both binaries, and inspect readelf -h/-l/-d.

# Copy the controlled fixture into a fresh writable dir; it creates no network
# or user-home dependencies. Fixture generates an input and restores source.
cp -R "$P/fixture" "$W/fixture"
bash "$W/fixture/probe.sh"
```

Optional separate XSH GNU/LLVM diagnostic, never concurrent with the Kache
trace or the timed pairs: run the named scope as a budgeted probe, not as
fleet full CI. Before the checked-only baseline the independent library test
compile was killed by SIGKILL, so don't count that attempt as a test.

```sh
cd "$W/xsh"
CARGO_INCREMENTAL=0 "$CARGO" test --locked -p xsh --lib -j 4 --timings \
  runtime::eval::lowered_run::indexed_run::explicit_run::tests::scalar_calls_respect_the_same_logical_depth_as_frames -- --exact
"$CARGO" test --frozen -p xsh --lib -j 1 -Z unstable-options --unit-graph
CARGO_INCREMENTAL=0 timeout 180 "$CARGO" check --frozen -p xsh --lib -j 1
```

The checked-only run reused the downloaded sources and existing target tree
from the interrupted test; don't count it as a clean build. Phase timings in
kache-phases.jsonl are selected Rustc pass spans from a separate library
compilation and can overlap. The reported RSS keys are snapshots at phase
boundaries rather than peak process-tree memory. The receipt includes all
29 replay actions and the four real build-script stdout hashes. No donor
installer, hosted workflow, system package mutation or Forge release was run.
