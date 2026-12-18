# Rust-stack R1 reproduction

This is experimental code on the research branch, not a fleet runtime dependency, release check or policy. The Python harness uses the standard library. The XSH graph projection uses the existing Buildlib kernel; it is not a new scheduler.

## Locked work and timings

Use a fresh disposable Linux x86-64 environment. The upstream Rust nightly component and Git source pins are listed in [R0's setup](../README.md). R1 used the same checksum-verified nightly 2026-11-09 GNU host with its official GNU and musl std targets. Keep the source pins and Cargo.lock SHA-256 exact:
- Kache 9fdff05299498b03ac3aa608e1f20c5d23a52cb0, root lock 363fefe24e580b9d8feb73068f5dbe1afaa31e12ddee2e98920d3ec963e5871b.
- XSH 72e987fc3f01e9fdc62b629a0389040da5b5db96, root lock e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0. The independent codec workspace lock is 0f011275e921e433930d2ac2208d0dd1abb8a5d4aa66765f75a5ab1c4dfe5838.

No host-wide installs or selected consumer repins. Freeze the inputs offline for measurements after running Cargo fetch from each actual repository/workspace directory: Cargo searches configuration starting at its *working directory*, not the directory named by an external --manifest-path. Use a private CARGO_HOME, HOME and target directory. Do not reuse uncontrolled target objects.

```sh
# W and R are absolute private research workspace and this repository/research/rust-stack/r1.
mkdir -p "$W"/{home,matrix-tmp,matrix}
export PATH="$W/tool/bin:/usr/bin:/bin" CARGO_HOME="$W/cargo-home" HOME="$W/home"
(cd "$W/kache" && cargo fetch --locked --target x86_64-unknown-linux-musl)
(cd "$W/xsh/crates/xsh-codec" && cargo fetch --locked --target x86_64-unknown-linux-gnu)
# Run cases serially unless the experiment itself explicitly models concurrent worktrees.
# This array needs Bash.
common=(--measure "$R/measure_v4.py" --tool "$W/tool/bin/cargo" --rustc "$W/tool/bin/rustc"
        --home "$W/home" --tmp "$W/matrix-tmp" --cargo-home "$W/cargo-home" --output "$W/matrix")
python3 -B "$R/matrix_v4.py" "${common[@]}" --suite kache --repo "$W/kache" --raw "$W/kache-results"
python3 -B "$R/matrix_v4.py" "${common[@]}" --suite codec --repo "$W/xsh" --raw "$W/codec-results"
python3 -B "$R/worktrees.py" "${common[@]}" --suite kache --repo "$W/kache" --raw "$W/cohort-kache-results"
python3 -B "$R/worktrees.py" "${common[@]}" --suite codec --repo "$W/xsh" --raw "$W/cohort-codec-results"
```

The harness pins guest CPUs 0–3, uses an independent timeout and blocking wait, checks native test IDs, error code/primary spans, file and lock hashes and artifact selection, and restores its experimental file edits. V3 used a polling wait and is explicitly not decisive. Keep instrumented Cargo/rustc diagnostics separate from the timing samples. The native trace extractor emits only scope-safe event fields; don't publish raw verbose command/environment receipts.

## Real static-musl replay and tool checks

Create a detached Kache worktree at W/capsule/kache pinned as above, a private W/capsule/home, and access to the verified tool and prefetched registry as W/capsule/tool and W/capsule/cargo-home. Run capture.sh for base, changed then generated. This deliberately captures a trusted single slice with pinned Cargo first; the replay is same-path with empty outputs, not a general replay API. Do not accept receipts from outside that private experiment.

For the typed Buildlib projection, put the exact [check_graph.xsh](https://github.com/laputa-systems/buildlib/blob/7f25666945e7d7f83dc94fe9d17e696d99e994ba/src/buildlib/xsh/check_graph.xsh) beside preview-buildlib-graph.xsh in graph/. Its Git blob must be 71e2ca3728c83f7b27f7cc486d0518fb391696ba. graph-probe.sh verifies the owned prebuilt XSH SHA and tests three real closed plans plus two malformed graph refusals. Full-completion waves do not reproduce metadata pipelining.

cache-pilot.sh uses the exact prebuilt Kache CLI and engine under an isolated socket and store; it does not install or configure Kache globally. Bank native results and wrapper counters separately. mitts.sh uses the verified upstream executable and offline, distinct test target trees; no package replacement or donor intake is implied.
