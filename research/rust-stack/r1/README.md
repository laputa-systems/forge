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
(cd "$W/kache" && cargo fetch --locked --target x86_64-unknown-linux-gnu)
(cd "$W/xsh" && cargo fetch --locked --target x86_64-unknown-linux-gnu)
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

Create an isolated detached Kache worktree and new scratch roots, using the exact source and lock above. For example, after the required compiler/registry prefetch using the repository's mirror config:

```sh
mkdir -p "$W/capsule/home"
git -C "$W/kache" worktree add --detach "$W/capsule/kache" 9fdff05299498b03ac3aa608e1f20c5d23a52cb0
ln -s "$W/tool" "$W/capsule/tool"
ln -s "$W/cargo-home" "$W/capsule/cargo-home"
for case in base changed generated; do
    bash "$R/capture.sh" "$W/capsule" "$W/capsule-results" "$case"
done
```

This deliberately captures a trusted single slice with pinned Cargo first. It
executes actual locked build scripts/proc macros and can replace the
destination target inside that scratch tree; it is **not an OS sandbox** or
general replay API. Use a credential-free disposable copy, no arbitrary
external command logs, and no source/targets already used by a developer.
If preparation is interrupted, inspect the private worktree before retrying.

For the typed Buildlib projection, put the exact [check_graph.xsh](https://github.com/laputa-systems/buildlib/blob/7f25666945e7d7f83dc94fe9d17e696d99e994ba/src/buildlib/xsh/check_graph.xsh) beside preview-buildlib-graph.xsh in graph/. Its Git blob must be 71e2ca3728c83f7b27f7cc486d0518fb391696ba. graph-probe.sh verifies the owned prebuilt XSH SHA and tests three real closed plans plus two malformed graph refusals. Full-completion waves do not reproduce metadata pipelining.

cache-pilot.sh uses the exact prebuilt Kache CLI and engine under an isolated socket and store; it does not install or configure Kache globally. Keep native outcomes and wrapper counters separate. mitts.sh uses the verified upstream executable and offline, distinct test target trees; no package replacement or donor import is implied. Run the mirror-compatibility test only in a disposable, credential-free, network-denied environment: the tested donor attempted its sparse registry's config.json even with the offline flags. Do not enable network on that donor command to make its offline comparison pass. For the positive vendored fixture, ordinary Cargo acquires locked archives first, then both test commands run offline against the same local checksummed sources.


## Larger scoped workloads and cohort admission

Do not run these alongside each other unless explicitly modeled. They are still
real target operations, not a replacement for the shipping static-musl XSH
qualification, feature policy, or exact full-suite proof.

```sh
# Run the higher-cost root and named native test/check scopes.
python3 -B "$R/engine-pilot.py" "$W" "$W/engine-results"
python3 -B "$R/xsh-check-pairs.py" "$W" "$W/xsh-check-results"

# Real codec public callable signature and unique default-feature manifest edits.
# --output must be a pre-created, isolated directory; --raw must not exist.
mkdir -p "$W/codec-contract"
python3 -B "$R/codec-contract.py" "${common[@]}" \
  --suite codec --repo "$W/xsh" --output "$W/codec-contract" --raw "$W/codec-contract-results"

# Worktree demand study: twelve ready, never more than four Cargo invocations admitted;
# each Cargo command uses -j1, sampling shares guest CPUs 0–3.
mkdir -p "$W/wider"
R1_CLIENTS=12 R1_ADMIT=4 python3 -B "$R/wider-worktrees.py" "${common[@]}" \
  --suite kache --repo "$W/kache" --output "$W/wider" --raw "$W/wider-results"
# Once the wider-study target directories are left intact for size evidence or
# removed from this private directory, run a distinct fresh-target cache trial.
python3 -B "$R/cache-burst.py" "$W" "$W/wider/worktrees-kache" "$W/burst-results"

# Preconditions: the isolated cache-pilot store was populated with its exact
# locked runtime; no global cache or daemon was initialized.
taskset -c 0-3 python3 -B "$R/cache-generated.py" "$W" "$W/generated-cache-results"
taskset -c 0-3 python3 -B "$R/cache-auto.py" "$W" "$W/adaptive-results"

# Run this only when mitts.sh has installed its verified scratch executable.
bash "$R/mitts-real.sh" "$W" "$W/mitts-real-results"

# If needed, use ordinary Cargo to fetch only the exact lock's remaining
# registry archives in the approved private Cargo home, with lock unchanged.
# Then Mitts runs offline on a supported checksum-vendored directory instead
# of relying on prefetched sparse-mirror state. This is a different experiment.
(cd "$W/kache" && cargo fetch --locked)
python3 -B "$R/mitts-vendored.py" "$W" "$W/mitts-vendored-results"

# After the previous check driver has restored W/xsh-check-source, check the
# job-budget intervention with private warm-state targets, not while another
# timed command is active.
python3 -B "$R/xsh-frontend-budget.py" "$W" "$W/xsh-front-budget-results"

# Narrow LLVM-only direct-linker comparison; working source stays detached.
python3 -B "$R/linker-pairs.py" "$W" "$W/kache-linker-results"


# Recompute compatible paired statistics. Supply named arms for the cache trial.
python3 -B "$R/analyze-r1.py" "$W/engine-results/samples.jsonl"
python3 -B "$R/analyze-r1.py" "$W/burst-results/samples.jsonl" plain cache
```

Run `engine-pilot.py` in available private scratch; the first cold arm is one
observation. The driver also retains a separate native build-analysis trace. Run
`mitts-real.sh` after it if collecting the retained target-size receipt; analogous
reproduction can use a separate spare-volume target. The XSH root driver only
produces checked metadata, and its errors and separately instrumented pass
traces are not substituted for executables. Its watchdog does not alter compiler
or test acceptance. Queue all such scopes only on admitted, appropriately sized
hardware, and respect temporary disk and memory headroom. Use a new private
store/output directory for a separate cold-cache test.

See [R1](../../../docs/research/rust-stack-r1.md) for exact lock/image digests,
results and explicit unavailable gates. Raw records are intentionally sanitized:
no personal environment values, raw command log or machine location is needed
to reproduce the named experiments.


## Data interpretation and fail-closed reproduction

- Keep every named arm's source, lock, test identities, target and profile
  matched. GNU and static musl are distinct cohorts. Successful `.rmeta` is
  not a linked program, and a test executable containing all compiled cases
  does not mean that every case executed. Retain failed compiles and exact
  test denominators instead of dropping them.
- A new empty target on a prefetched source store is different from a new
  machine or an empty action store. An immutable hit with identical inputs
  tests restoration, not code generation, and a negative command without
  a test launch does not count as an executed test. Use fresh independent
  target and source directories when repeating a stopped experiment.
- Keep sufficient writable scratch *before* launching the codec unique
  feature cohort. The first attempt actually ran out at 19 complete records;
  with a 2,250 MiB minimum-entry preflight the independent complete rerun
  retained both target directories (about 1.80 GB total) and produced all 21
  records. Do not remove arbitrary compiler intermediates mid-case; preserve
  data and only reclaim benchmark-owned objects after the run.
- The sampler's Linux RSS is per observed process group and can overcount
  shared mappings. Summed waited CPU is not wall time and individual peak
  RSS values are not aggregate concurrent RSS. Cache restore counters are
  reported logical copies/links, not measured physical disk writes.
- Keep uninstrumented timing runs and Rustc/Cargo attribution runs distinct.
  The named pass receipts intentionally filter out tens of thousands of nested
  Rustc events; the drivers regenerate the full local diagnostic logs, which
  can contain paths. Summing nested names is not a phase breakdown.
- Only the minimal checksum-verified donor executables were run, in a private
  disposable environment for pinned fixtures. No donor implementation was
  vendored into Forge. The donor's offline mirror failure and its
  checksum-vendored success are distinct evidence, not competing performance
  points. No alternative frontend was run.
