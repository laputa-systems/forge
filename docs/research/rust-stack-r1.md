# Rust stack replication R1: work in progress

R0 was a feasibility notebook, not a qualification or architecture conclusion. This branch does not change Forge main, consumer pins, releases or policy.

## Exact XSH host-feasibility control (18 December)

XSH `72e987fc3f01e9fdc62b629a0389040da5b5db96` and lock SHA-256 `e0765d6835cd83518014a265136dceee11d038600ab79793be6c399735e0e3c0`. The official nightly-2026-11-09 x86-64 GNU Rustc and Cargo were verified against the same R0 manifest. This is an LLVM/GNU control, **not** the shipping musl/Forge suite.

- One compiler run at a time. Cargo jobs=1, and `--jobs-frontend=1 --jobs-backend=1` for the XSH root rustc invocation. Four guest CPUs pinned. After the separate locked fetch, `cargo test --lib --frozen -p xsh -j1 --no-run --timings` built the native root libtest in 244.296 s. The known exact logical-call-depth test then passed in 0.215 s command wall (test harness 0.06 s; 3,544 filtered). This isolates R0's overlapping SIGKILL as a feasible workload; it does not diagnose the old kill.
- Peak sampled RSS sum within the command's process group: 6,278,877,184 bytes (5.85 GiB, shared mappings may be counted twice); lowest guest MemAvailable: 1,450,995,712 bytes (1.35 GiB). Nine visible AMD EPYC 9V74 CPUs, about 9.73 GiB guest RAM, no swap. No visible CPU/thermal/PSI/cgroup budget controls, and no dedicated physical host claim.
- Cargo timing: 266 total units, 66 fresh / 200 executed; XSH root libtest starts at 81.64 s and runs for 162.62 s. Observed latest finish 244.26 s. Total covered phase boxes (other units) are 61.49 frontend and 19.66 codegen **unit-seconds**, not wall scheduling or XSH root attribution; the dominant root has no phase breakdown in that report. Five full-result unlock edges and 111 metadata unlock edges were recorded. The XSH root plus its observed full-result prerequisite give a 164.99 s lower bound, not the whole declared DAG critical path.

The disposable cloud host disconnected around 09:23 UTC and rolled back scratch data, including the original raw test/measurement records and a partial Kache matrix. The fixed results above are direct observations retained from the agent's tool readbacks; the lost raw matrix has no performance conclusion and is not mixed into the rerun. Subsequent evidence is checkpointed in small blocks directly to this research branch.

The locked XSH image index and amd64 manifest were independently fetched and SHA-256 verified. Index `dab9277ced46529d1845ade78b6b7e82761790f898fc2bdbf4114cbb26e401c5`, amd64 `a9c201dd431a9a40e6a7a05fd3b6121de7b87763908a6d95d948c9e11799f984`: 1,268 MiB compressed before unpacking/testing. The production suite invokes Docker with privileged runtime semantics that this experiment is not allowed to reproduce.
