# Rust development stack: independent frontend and build-system research

Status: R2 complete on its measured scopes; no production rollout authorized. Owner direction: 2026-12-18.
The [R2 verdict, architecture and cross-repository roadmap](research/rust-stack-r2.md) supersedes the
R1 summary below where they differ: keep rustc and Cargo, restore from a seeded store on worktree arrival
and keep private incremental state after, and converge Forge's store onto Kache through the Forge receipt
provider (FKC-01) once it qualifies. The native Linux ARM64 and XSH-suite Forge differential remains blocked.
See the [measured decision, evidence and phase-2 handoff](research/rust-stack-r1.md)
and [historical R0 notebook](research/rust-stack-preliminary-verdict.md).
Retain mandatory rustc and Cargo's resolver/executor. Use private incremental
reuse for retained worktrees and verified immutable Kache reuse for ephemeral
targets only where qualified. The replay and supported vendored alternatives
show bounded executor feasibility, not a reason to replace Cargo. The
independent frontend and production executor-replacement gates were **not
met**; the production static-musl Forge differential remains **not run**.
Do not activate the conditional A/B frontend lanes or change a pin based on
this decision. Apply the independent phase-2 gates from the measured handoff and the
[R2 steering below](#9-r2-steering--close-strategic-research-prove-reuse-integration).
Campaign: `rust-stack-research`. Activation: owner-dispatched preliminary research, 2026-12-18. Owner: Forge.
This is separate from [forge-critical-path](roadmap.md), not a prerequisite for it.
Read [charter.md](charter.md), [architecture.md](architecture.md), AGENTS.md and the
[Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md).
No changes to consumer defaults, release pins, supported targets or publishing as
part of research. The current Forge qualification campaign continues uninterrupted.

## 1. Question and decision

What is the best *whole* Rust development stack for a fleet we own, from locked source
and dependency resolution through native execution? Forge already replaces LLVM in
the Rust code-generation path. It still relies on Cargo, a pinned rustc frontend and
middle-end, rustc's unstable internal interfaces, and its compilation-unit model.
Do not assume that removing any particular dependency is itself a win.

Optimize the actual agent/human edit -> diagnostics -> tests -> executable loop,
clean reproducible builds, native binary performance and size, compiler correctness,
maintainability, bootstrap/provenance and total system complexity. Decide independently:

- **F**: retain rustc, extract/reuse upstream compiler components, or adopt a genuinely
  independent semantic frontend. A faster parser is not a Rust compiler.
- **B**: retain Cargo, bypass its orchestration with Buildlib, or use a minimal
  Cargo-compatible resolver/driver. Preserve the ability to consume upstream crates
  and checked-in manifests/locks without a bespoke package ecosystem.
- **C**: retain Forge backend and kache/Buildlib ownership boundaries; prove whether
  finer-than-crate reuse pays. Compare with integrated candidates as controls, not
  as an instruction to replace Forge. A superior whole-stack alternative may be
  recommended only with evidence of the cost of discarding existing qualification.

A valid outcome is "keep rustc + Forge and replace nothing", or a small isolated
improvement, or a deferred dependency on upstream progress.

Measure before choosing an axis. The frontend axis (F) only pays if frontend work
(expansion, resolution, type and borrow checking) dominates the measured edit loop
after rustc's own knobs are tuned. If codegen, linking, orchestration or tests
dominate instead, F stays a reference study and the campaign's effort goes to B
and C. R0's time attribution decides this before any adapter lane starts. No production migration
until separately authorized. Do not commission a seventh greenfield Rust compiler.

## 2. Starting evidence and pinned donor set

The following revisions were retrieved from default branches on 2026-12-18, not
built or certified. Use immutable SHAs, not branch names. Record license, exact
submodules, upstream toolchain, patch provenance, dependency lock, acquisition hashes,
host/target, and build command before measuring. If a donor does not build at the
listed revision, report it; a follow-up revision is a separate experiment, not a
silent replacement. Inspect the actual workspace and module boundaries first.

| Role | Repository and revision | Reason / limitation to test |
|---|---|---|
| Fleet reference | [Forge](https://github.com/laputa-systems/forge/tree/f71217ce201ebd0cd89977f4286cb8f5d1878b32) | Existing MIR lowering, SSA IR, optimizer, native backends, verifier and store. Start with the approved consumer nightly in sources.lock.json, not a new toolchain. |
| A primary | [rust-analyzer](https://github.com/rust-lang/rust-analyzer/tree/5964147a21552c9ac2d67144e90ec8af8c068829) | Established incremental parsing/expansion/resolution/HIR/type/trait infrastructure; analysis is not a sound executable compiler. |
| A bridge | [rustd](https://github.com/DioxusLabs/rustd/tree/ebcd234a02f769e380875b8b80e18164bba1b353) | Existing RA-to-native lowering, ABI/layout, incremental function caching, linking; prototype lacks borrow checker, uses rustc for dependencies/build scripts/macros. Use its own pinned RA submodule first; compare newer RA only after reproducing the bridge. |
| B primary | [Blaze](https://github.com/indexable-inc/blaze/tree/feca61042d7938ffa6d17dc41ad7f8a78483b289) | Clean-slate frontend, ZIR/AIR/LIR, type/trait/borrow/consteval, own build graph. Inspect actual current implementation rather than v1 claims. |
| C comparison | [Relax](https://github.com/makepad/relax/tree/044548143c2c52f8a9b96765ab65a630052bb6fc) | Independent frontend, RIR, JIT/AOT, own std path. Development-oriented; author warns against release use. Compare checked-first execution, not speculative runs. |
| Reference | [mrustc](https://github.com/thepowersgang/mrustc/tree/a183c7b4726bbc1af1a853172ee52cf107b6af63) | Independent C++ compiler/bootstrap and minicargo; useful breadth reference, assumes valid ownership input. |
| Reference | [gccrs](https://github.com/Rust-GCC/gccrs/tree/78eb2c53e8334e5cd8631d34c251d373188feeaa) | Long-running independent compiler, kernel/no_std work; GCC coupling, incomplete modern Rust. |
| Reference | [gorustc](https://github.com/can1357/gorustc/tree/677e2ca0288f2c3e4f91a361a68379c50baa485d) | Port of rustc frontend/middle-end to Go; no borrow checker, limited platform/host compilation; informative but not a primary donor. |

Additional specification/oracle pins: [Polonius](https://github.com/rust-lang/polonius/tree/bfd4c945b7713d0e66a3cde80475d9a4494740df),
[a-mir-formality](https://github.com/rust-lang/a-mir-formality/tree/a99ab33be397afefffdec9c0a9eaeb8b8b344a3a),
[MiniRust](https://github.com/minirust/minirust/tree/44fa04ec803065dded1d709fceb9d5a59de2b2ec),
[rustc_public](https://github.com/rust-lang/rustc_public/tree/ecb8864e4c3e5290d59b1a62cf7ca655418ff209).
These cover different layers, are not complete specifications, and do not confer
soundness on a compiler that uses them. Pin Miri and the rustc UI suite to the exact
reference toolchain/source when the campaign starts.

Read [Jyn's article](https://jyn.dev/rust-needs-to-decentralize) as a discovery seed.
Lust and rustc-php are watchlist-only unless new evidence changes their capabilities.
Do a bounded follow-up scan of GitHub (including forks, issues, PRs, actual commits),
HN/Show HN, Lobsters, Rust Internals, compiler team reports and papers. Record only
new candidates or changes that could alter the decision; no open-ended research loop.
For build orchestration inspect current Buildlib and kache contracts plus Cargo's
resolver/unit graph, Blaze manifest/build components, minicargo, Mitts, rules_rs
and cargo-buckal. Pin the specific build-system donor revisions selected in the
first acquisition commit; their suitability has not yet been established.
No mandatory adoption of a whole alternative build framework.

Blaze-specific caution: its current docs/harness.md records removal of rustc/Cargo
differential comparison on 2026-10-30; docs/results.md and README warm-edit numbers
describe earlier architectures. Its no-rustc policy is a stated goal/constraint,
not proof of full self-hosting or compatibility. Check actual source, logs and
tests, not declared ambition. Its optional language extensions, own std, CLI,
networking, database and unrelated infrastructure are not fleet requirements.

## 3. Architecture and seams

Inspect current `crates/rustc_codegen_forge` (MIR lowering, type/layout queries,
monomorphization, intrinsics, LTO/link integration), `forge-ir`, `forge-opt`,
`forge-codegen`, `forge-aarch64`, `forge-x86_64`, `forge-object`,
`forge-interp`, `forge` facade and `forge-tool` before editing.
Use the existing public Forge IR builder/verifier and compile facade directly.
Do not introduce another general-purpose IR or trait abstraction in advance.
The plugin consumes more than MIR: layouts, ABI, instance identity, type/trait
answers, constants, static allocation/relocations, target features, panic/unwind,
drop glue and linkage. Rustc MIR is unstable and not a portable contract.

Coordinator owns the smallest typed handoff actually needed by both donors:
target data layout; normalized monomorphic function with stable local identities;
calling convention, symbol/visibility and external declarations; initialized data,
relocations, alignment; explicitly lowered control flow, cleanup/drop semantics;
intrinsic semantics; errors/refusals; source provenance. Prefer direct construction
of Forge IR, with fixture-level serialization only where useful to reproduce a
failure. Verify before optimization and after transformations. Capture representative
inputs from the existing rustc adapter as a reference, not a runtime dependency of
an independent path. Keep rustc-bound types out of any new independent adapter.
Do not change the production plugin's ABI or existing call sites to satisfy a
speculative interface. Only extract genuinely common pieces after two concrete
consumers show the need.

Build orchestration is a separate axis: source acquisition and pins through
Buildlib; dependency resolution/feature unification and exact unit DAG; per-unit
target/host settings; hermetic execution of build scripts and proc macros; native
link and artifacts; typed diagnostic/test results. Keep kache as shared cache
owner according to its existing contract; do not implement another distributed CAS,
scheduler, build DSL or daemon unless measured unmet requirements justify it.
Content-addressed keys must include complete semantic inputs, toolchain/target,
features, environment and generated outputs, not just a file hash. Treat proc
macros/build scripts as executable inputs with explicit trust and isolation;
never run an unreviewed donor installer or arbitrary dependency code on the host.
Use isolated disposable research environments, pinned sources, no secrets.

## 4. Execution plan: independent work, early integration

Use existing orchestration/worktrees; one writer per module. Keep prototypes outside
the production workspace or in a clearly isolated experimental workspace so its
dependencies do not inflate the release. No new release target, automated macOS
CI gate, service, management layer or bespoke merge queue. Small tested merges
inside the research branch; coordinator owns shared fixture schema, baseline
lock, integration and decision record. The owner chooses when to activate, after Stuff STUF-225 and the Forge qualification
critical path no longer compete for the necessary hosts, runners or review capacity.
R0 may be separately authorized as a cheap profiling-only exercise; that does not
activate donor implementation.

### R0 — freeze the experiment, one coordinator

- Pin Forge and all consumer source snapshots (XSH, Play, kache, crabc, Asterinas,
  Buildlib) and lockfiles, compiler/source/sysroot versions, targets, allocator,
  libc, linker and profiles. Record Rust version skew; use each donor's supported
  Rust version for a reproducibility run and a common compatible fixture set for
  comparisons. Never compare different semantic modes as though identical.
- Inventory source dependencies and host/target build commands; map actual
  rustc -> Forge adapter operations and dependencies. Capture reference LLVM and
  Forge no-fallback outputs and timings (separate backend from frontend time).
- Supply one tiny executable corpus, one cross-crate fixture, compile-fail cases,
  expected stdout/exit/traces, reference object metadata and one shared runner
  interface. Start with synthetic data so no lane waits on large builds.
- Review donor licenses and third-party provenance; record what is reusable and
  incompatible before vendoring. Build only in disposable environments.
- Measure a tuned-upstream control before any donor work: the pinned rustc with
  the settings the fleet could adopt today. Probe the exact pinned compiler's flags:
  parallel frontend (`-Zthreads` or `--jobs-frontend` as supported), Cargo jobserver
  and backend/linker parallelism, `-Zshare-generics`, incremental, codegen units,
  normal Cargo pipelining, fleet linker, split debuginfo and equivalent test selection.
  Measure rather than assume each knob helps; record unsupported combinations.
  Avoid running a redundant `cargo check` before `cargo test` unless measuring a
  separate diagnostics workflow. Sweep representative thread/job combinations under
  the fixed total CPU/RAM budget, including concurrent worktrees; retain the best
  reproducible settings per workflow. Compare the current deployed configuration,
  defaults and tuned controls; tune Forge separately where qualified, without
  sacrificing equivalent semantics or output profile. Attribute each gain once.
- Attribute the checked edit -> test loop on XSH and kache (leaf edit, shared
  dependency edit, signature change; 1 and 12 worktrees; kache warm and cold) to
  process startup, resolution and scheduling, frontend phases (`-Zself-profile`
  or `-Ztime-passes`), codegen, link and test execution. Publish the table with
  the R0 manifest. Collect uninstrumented wall-time pairs and separate diagnostic
  traces (Cargo timings, rustc self-profile, process/link/test spans). Reconstruct the
  unit DAG's critical path; overlapping task durations or summed CPU time are not
  fractions of wall time. Report CPU work separately, plus queueing, memory pressure,
  end-to-end per-agent latency and aggregate throughput at fixed host capacity.
  Include actual cache hit/miss reasons, duplicate work, key invalidation and bytes.
  Record cold and warm results separately; identify a representative scenario mix
  before looking at outcomes, rather than selecting the fastest example afterward.
- **Axis gate.** A 40% addressable frontend share admits at most a small A/B first
  slice, not a commitment to a new compiler. Amdahl's ideal bound is 1/(1-p+p/s),
  where p is the addressable critical-path share and s the plausible component
  speedup. At p=0.40 even infinite speed gives 1.67x; a 2x goal with a 5x component
  speedup requires p>=0.625. Estimate the achievable total gain from measured
  phase acceleration AND explicitly demonstrated elimination of work, not from raw
  phase percentages. Admit A/B on >=40% share in a representative workload, or
  evidence of strategic independence value / avoidable work approved by the owner;
  otherwise use a bounded source-inspection survey in E. For C use >=20% addressable
  orchestration or demonstrated avoidable downstream work (e.g. cross-worktree
  duplicate compilation, false cache misses, scheduling stalls). Do not count all
  cache misses as orchestration overhead or double-count their compilation time.
  A cheap graph/cache-key audit in R0 is allowed regardless. Prioritize C if it
  has the strongest measured opportunity. C may use tuned rustc+LLVM as an explicitly
  named executor-isolation control if Forge is unavailable; never present that as
  a Forge result. Coordinator records the achievable bound, cost and gate decision;
  owner may override. No adapter implementation before the gate.
- Deliver: immutable input manifest, reproducible commands and initial reference
  results; identify which evidence is missing due to hardware or toolchain skew.

### R1 — parallel admitted lanes, start after R0's axis gate and fixture/interface readiness

| Lane | Owner boundary | Concrete deliverable |
|---|---|---|
| A: RA/rustd | isolated RA adapter | Reproduce rustd at pinned submodule, identify RA APIs and rustd lowering that can be retained; replace Cranelift/LLVM emission for a small executable with verified Forge IR. Map every remaining rustc-dependent operation; estimate missing semantics and dependency closure. |
| B: Blaze | isolated Blaze adapter | Reproduce current CLI build/check/test and self-host status as available; trace ZIR -> typed/mono -> LIR boundaries and choose earliest practical typed handoff. Lower the same executable to Forge without importing unrelated runtime/tooling. Test ownership rejection and actual std support, not declarations. |
| C: build graph | isolated driver experiment | Derive exact unit graph with Cargo as oracle; preserve manifest/lock semantics and host/target split. Replay a locked real workload using Forge and Buildlib without Cargo in the build executor; distinguish resolver reuse from full replacement. Compare Mitts/Blaze/minicargo only on demonstrated useful seams. |
| D: verification | shared corpus/runner, sole writer | Build differential positive/negative suite, compile/link/run and object checks, expected rejection taxonomy; test existing Forge baseline immediately. Qualify A/B artifacts as they arrive; maintain minimized regressions and corpus denominators. |
| E: measurement and donor survey | benchmark runner and evidence | Reproduce donor-reported measurements where possible; capture clean/warm/branch/worktree runs and frontend vs codegen/caching breakdown; inspect Relax/mrustc/gccrs/gorustc and identify specific transferable algorithms, licensing and costs. |

Run in two phases. Phase 1 is R0, D's baseline harness, E's measurements and the
lanes the axis gate admits. Phase 2 continues an admitted lane past R2 slice 2
only on its axis-specific feasibility gate in section 5 and an evidence-backed
benefit/maintenance projection. Each lane has a fixed budget set at activation
(worker sessions, calendar days and host/core-hour ceiling). A/B first-phase default
ceiling: two worker sessions per donor and two calendar days, including reproduction;
no full borrow-checker implementation or sysroot port in that budget. C's first
phase ends at one real locked graph replay and cache-key diagnosis. A lane that
exhausts its budget stops and reports; only the owner may extend it. Phase 2 requires
explicit owner approval of the evidence and next budget. Fleet CI speed (Stuff STUF-225) and forge-critical-path keep
priority for hosts, runners and review.

A and B run independently. C does not wait for a new frontend; D and E do not wait
for adapters to start testing baselines. Coordinator reviews the first vertical
slice from either donor as soon as it works. Reassign available workers to the
measured bottleneck or missing verification; do not serialize all lanes on R0
beyond the inputs actually needed.

### R2 — progressively harder vertical slices

1. Source -> independently typed scalar function/branches -> Forge IR -> ELF
   -> native run, with an intentional invalid program rejected. No rustc
   process in the experimental compile path; reference execution is separate.
2. Generics/traits, layouts, multi-module and cross-crate references, structs/enums,
   slices, calls and statics; real native binary and symbol/relocation evidence.
3. Ownership, reborrows, lifetimes, moves, closures, drop order, match ergonomics,
   const evaluation, unwind/abort, intrinsics/inline asm where supported. Add
   proc macro/build-script fixture with verified host artifact provenance.
4. Compile pinned upstream `core` and `alloc` (without prebuilt rustc artifacts
   for independence claims); then selected std functionality and a real small
   fleet crate. Separate "can link existing sysroot" from "can build own sysroot".
5. Attempt representative consumers: Forge's pure IR/optimizer crates and crabc
   (no_std/ABI), kache and XSH (dependency graph, CLI, tests), Play (SIMD/runtime),
   finally Asterinas freestanding builtins/kernel if earlier gates justify it.
   Do not require full kernel support merely to decide whether a donor is worth
   continuing. Build/native tests use existing consumer workflows and real fixtures.
6. Optional integrated prototype: independently selected frontend and build executor,
   with existing Forge and kache/Buildlib. Integrate only after individual benefit
   and correctness evidence. If neither frontend donor passes minimum feasibility,
   stop frontend work rather than forcing an adapter; C can proceed independently.
   C has its own sequence: oracle graph -> exact locked replay -> real incremental
   edit/cache invalidation -> multi-worktree measurements. It need not pass frontend
   milestones.

At each slice publish actual commands, source/patch hashes, results, coverage gaps,
unsupported constructs, code retained/removed and a clear go/no-go. Do not implement
all semantic features before checking the viability of the first end-to-end slice.

## 5. Correctness and semantic acceptance

Rust safety checks are mandatory, not an optional parallel job. Experimental
compiler refuses unsupported constructs, never silently delegates to rustc/Cargo
or executes a program known to fail checking. External reference runs are named,
separate and not counted as successful independent builds. Distinguish (1) rustc
checking but alternative codegen, (2) alternative frontend plus rustc-built
dependencies, (3) complete independent compiler and sysroot; (4) independent
build executor with Cargo resolver vs no Cargo. A missing feature is not a pass.

Use rustc as operational compatibility oracle, upstream UI run-pass/run-fail and
compile-fail tests at pinned revision, real crate tests, minimized regressions,
property/differential generated valid programs, Miri on applicable defined
programs, and relevant formal/spec examples. Use separate positive and negative
denominators: attempted / passed / refused / wrong accept / wrong reject /
miscompiled / crash / skipped with reason. Compare observable results, drop
traces, constants, type layout, ABI/symbols/relocations, panic/exit behavior and
diagnostic class/span where relevant, not exact diagnostic prose or identical
machine code to LLVM. Avoid testing undefined behavior as a golden output.
Independently exercise lifetime variance, HRTBs, trait/associated-type normalization,
two-phase borrows, reborrows, move/partial initialization, mutable aliasing, async
and generators, unsafe obligations, macro hygiene and cfg/edition resolution.
Unsupported categories are explicitly quarantined. Add counterexamples to each
newly discovered class; do not delete failing reference tests or edit expected
results to accommodate donors.

Check host/target ABI separately (C and Rust calling conventions, aggregates,
alignment, layout, unwinding, atomics, SIMD, stack and TLS, runtime builtins).
For freestanding work retain existing opt-in and archive member provenance gates.
Check dependency/feature resolver versions, workspace inheritance, lock identity,
target predicates, features, build script output, proc macro expansions, generated
files, link order and exact artifact ownership. Record dynamic execution trace
or equivalent trustworthy process/artifact audit; distinguish no LLVM from no rustc.
Repeat fresh builds twice, verify deterministic bytes under identical inputs
where required and explain any nondeterminism. Cache tests must mutate each
semantic key input and show misses/reuse as expected; independently check
cold outputs so a cache hit cannot hide a codegen or semantics failure.

**Frontend feasibility gate:** at least one independent source-to-native vertical
slice, cross-crate fixture, no accidental fallback, zero observed wrong accepts or
miscompiles on a predefined supported fixture subset (including meaningful negative
ownership/lifetime cases, not just syntax/type errors), and complete evidence of
remaining gaps. Unsupported/refused cases are not conformance passes. **Build-executor
feasibility gate:** exact oracle unit/feature graph and equivalent outputs/tests on
one locked real workload, explicit host/target and generated-input provenance,
correct invalidation and no hidden Cargo executor, plus a measured opportunity
against the same tuned compiler/backend. It does not require an independent frontend. A donor without safe-code rejection can still be a reference or
explicit rustc-checked edit-loop experiment, never an independent candidate
qualified for production. **Promotion is not part of this campaign**: a subsequent
proposal must define a full consumer-specific conformance envelope, security and
soundness review, native test coverage, deterministic publish/rollback, and no
unresolved correctness defects within that envelope.

## 6. Performance and complexity protocol

Primary native Linux x86-64 and aarch64, with fleet musl inputs; crabc comparison
only after holding compiler fixed. Apple Silicon macOS is a local optional
comparison, not CI gating. Cross/emulation can unblock functional exploration
but cannot substitute for native performance/qualification. Preserve current
platform floor; do not restore dropped platforms. Use dedicated idle hardware,
fixed core count, CPU governor/power profile, comparable memory, compiler options,
target CPU/features, linker, debug info, optimization and panic mode. Match
semantics including borrow checks and tests. Run paired/interleaved >=5 repetitions
for steady-state benchmarks (more for noisy data), report median and spread,
individual samples and absolute wall/CPU/RSS/storage; note cold-cache definition,
warm state, machine details and confidence. Separate setup/download from build.
Do not compare lazy first frame to full optimized binary build; report both
time-to-useful-result and completion, and JIT latency vs steady-state execution.

Compare current fleet configuration, Cargo+rustc+LLVM defaults, tuned
Cargo+rustc+LLVM, tuned Cargo+rustc+Forge (no fallback), Cargo-free executor with
the same tuned compiler/backend, and donor frontend+Forge with the same executor
as its matched reference; integrated donor native mode is an additional reference.
Measure architecture-level gains against the best available tuned compatible
control. Isolate frontend gains against tuned rustc+Forge and executor gains against
the same compiler/backend/profile; measure combined gains separately. Forge controls
exist only for workloads already demonstrated without fallback; elsewhere mark the
Forge comparison unavailable. An explicitly labelled LLVM-only executor experiment
is a separate useful result, never a substitute for a missing Forge result. Record frontend parsing/expansion/type/borrow/
mono time, codegen/optimization, link, scheduling, test execution, cache read/write
and process startup. Disable incremental/store and wrappers for cold proof; warm
and cross-worktree experiments explicitly enable identical documented mechanisms.

Scenarios: clean checkout, no-op build, edit leaf body, shared dependency body,
signature/trait change, macro/build-script or manifest/feature change, invalid
edit -> useful diagnostic -> fix, test selection vs full test run (prove equivalent
coverage), many worktrees (1/4/12), cache cold/warm/remote reuse, concurrent agents,
fresh process vs persistent state, and repeated deterministic artifacts.
Use actual pinned fleet workloads plus a bounded synthetic DAG to isolate causes.
Collect resulting executable size, native runtime/throughput on existing Forge/XSH/
Play workloads, peak compiler memory, total CPU, disk/remote transfer and rebuild
granularity. Do not count a skipped check or optimization as speedup.

Provisional decision thresholds (research hypotheses, not promotion gates):
seek >=2x median end-to-end checked edit-to-test improvement or >=25% cold build
improvement against the best matched tuned baseline on at least two real
representative workloads; retain a path below
these only if it demonstrates substantial removal of dependencies/maintenance or
a strategic capability with measured costs. For comparable optimized code target
<=3% runtime regression and <=5% binary size growth versus rustc+Forge; explain
exceptions separately rather than averaging away tail regressions. Report p95
where sample size supports it. Track LOC/dependency closure by retained semantic
component (generated/vendor separately), patch delta, build/bootstrap footprint,
public/internal unstable APIs, time to fix representative frontend bug, upstream
churn and upgrade burden, and code/system mechanisms deleted. Do not use source
line count alone as quality.

## 7. Decision package and stop conditions

Coordinator commits one concise evidence-backed decision record and links to
machine-readable raw results, commands, minimized repros and prototype branches.
For each combination rank correctness/coverage and reproducibility first (hard
gates, not compensable by speed), then developer latency, cold work, native
quality, maintainability, dependency/operational reduction, and migration risk.
Use explicit evidence tags: measured / reproduced / source-inspected /
author-reported / unverified / unsupported. State confidence and blockers.
Recommend one direction, its strongest alternative, conditions that reverse
the decision, and a bounded next campaign with cost/ownership/dependencies.
Don't manufacture a numerical aggregate that hides hard correctness failures.

Stop early on incompatible license/provenance, inseparable unrelated stack,
inability to emit the vertical slice after a bounded diagnostic attempt, repeated
wrong accepts with no credible semantic plan, or cost exceeding measured benefit.
Keep useful isolated regressions/research notes and discard failed prototypes.
Record why each eliminated donor lost; if the evidence is inconclusive, retain
rustc+Forge and name the upstream milestone that would reopen research (for
example a material upstream frontend speedup/stabilization, a stable
`rustc_public` covering what the Forge adapter reads, or a donor independently
compiling `core` while rejecting a predefined ownership/lifetime/unsafe-obligation
negative corpus). Parallel frontend became nightly-default in November 2026;
verify the pinned nightly and distinguish this from stable-channel availability. No
permanent fork, dependency expansion, consumer repin, build-system migration or
release until owner approves the recommendation. The goal is fewer mechanisms
and a better Rust development stack, not independence at any cost.

## 8. Completion checklist

- [ ] R0 pins, reference harness, trust and licenses recorded.
- [ ] Tuned-upstream control and edit-loop time attribution published; axis gate decided.
- [ ] Admitted RA/rustd and Blaze lanes attempted the shared native vertical slice
      within budget, or documented gate-based deferral/source-inspection findings.
- [ ] Admitted Buildlib-based executor experiment and graph comparison complete,
      or documented gate-based deferral; explicit unavailable comparisons.
- [ ] Relax and established independent compilers evaluated as targeted donors;
      no unsubstantiated compatibility claims.
- [ ] Semantic test matrix and no-fallback evidence with complete denominators.
- [ ] Fair native performance, cache and complexity evidence, including failed
      experiments and hardware limitations.
- [ ] Decision record with retain/replace/defer recommendations for each axis,
      migration costs, exit strategy and next owner-approved steps.


## 9. R2 steering — close strategic research, prove reuse integration

Direction following review of [R1 at a8f84939](https://github.com/laputa-systems/forge/blob/a8f84939a89be57a527867cf01ef56a3f8479808/docs/research/rust-stack-r1.md):
retain rustc and Cargo (resolver **and** executor). R1 is enough to defer
independent semantic frontends and replacement executors on the measured
workloads. Archive the sealed replay and Mitts probes as evidence, not product
code. No new semantic daemon, resolver, scheduler, CAS, IR or generic build
framework. Reopen only on the existing decision gates or explicit owner
direction. Do not repeat R1's donor survey or grow its experimental harness
without a concrete unanswered question.

The next question is how much of the observed reuse benefit survives the actual
agent lifecycle, and how to preserve it with the qualified Forge backend.
R1's ~32x fresh-target local seeded-cache makespan improvement is not a dirty
edit or remote-store result; ~4.5x whole-root XSH check improvement is metadata
only; Kache adaptive warm edits did not demonstrate a general speedup. Preserve
these distinctions. No promotion claims from GNU-hosted or scoped LLVM results.

### R2-A — Forge/Kache closed artifact contract (highest architectural priority)

Start immediately with source inspection and a bounded isolated prototype, in
parallel with B and native-host preflight C. Pin the actual selected Kache,
Forge, Buildlib and consumer revisions and tool/engine/backend bytes. Inspect
Forge's real wrapper, store, LTO, backend selection, host-helper and object
contracts and Kache's Rust compiler cache eligibility, backend trust, output
enumeration, remapping, target GC and daemon/local paths. Compare the current
separate mechanisms before proposing any replacement.

- Prescribe one owner per responsibility: Cargo resolves/schedules; rustc
  checks and owns private mutable incremental state; Forge owns native lowering,
  optimization, LTO semantics and backend-specific artifacts; Kache owns generic
  immutable action reuse/transport/eviction; Buildlib pins and supplies the
  environment and resource admission. usr supplies the existing agent lifecycle.
  Treat this as the preferred hypothesis, not proof that Forge's LTO store can
  be removed.
- Design the smallest closed output receipt that supports a genuine Forge action:
  object files, metadata, archives, LTO modules/sidecars, dep-info, emitted
  diagnostics/status as applicable, host vs target role, complete dependency
  closure, compiler/sysroot/backend dylib and dynamic dependencies, ABI/profile,
  feature/config/env/generated inputs, path-remapping policy and output digests.
  Check the actual code and output modes; do not invent universal artifact types.
  Bind trust to exact reviewed backend identity. Never disable Kache's unqualified
  backend guard or stack wrappers as a shortcut. No unchecked cache hits, shared
  mutable incremental directories, or implicit fallback.
- On a disposable trusted scope, first establish reference outputs with stores off,
  then test seeded restore across two paths, source/feature/build-script/generated
  input changes, backend/ABI changes, missing/corrupt sidecars, incomplete or
  incompatible output receipts, compile failures and interrupted restoration.
  A bad or unverifiable receipt must refuse or miss safely; a partial restoration
  must not masquerade as a complete hit. Check actual executable behavior, native
  artifacts, LTO and host/target provenance, and repeat fixed-path byte equality
  separately from cross-path semantic equivalence.
- Prototype through existing seams only where justified. Compare current separate
  paths versus the proposed single trusted output contract at matched compiler,
  profile, target, store condition and workload. Exercise XSH and a second real
  consumer on an eligible native host before claiming joint qualification. Measure
  CPU/wall, cache bytes, duplication, disk and retention; show precisely which
  machinery could be deleted. Keep specialized Forge storage until equivalence is
  proved. If C is blocked, finish interface analysis, fixture-level negative tests
  and a pinned handoff, but label live integration and performance unavailable.

### R2-B — replay realistic agent lifecycles, derive a practical policy

Use R1's calibrated harness and existing consumer commands, not a new agent
orchestration system. Predeclare a representative workload mix from real fleet
operations (XSH plus Kache, or clearly named comparable native scopes); retain
source snapshots, edit sequences, expected diagnostics and test outcomes. Use a
fixed shared CPU/RAM/disk budget, with both single-client and 12-ready/four-admitted
conditions or the actual admitted capacity. Run balanced paired blocks on isolated
hosts; use at least ten pairs for decisive scoped comparisons, and >=30 representative
pairs per decision-critical stratum before claiming rollout p90.

- Replay new worktrees from a common pinned base; unique successive body edits,
  checked invalid edit and repair, shared dependency/signature/feature/generated
  changes, matching checks/tests, teardown and later agents starting from both
  original and evolved bases. Include short-lived and long-lived worktrees and
  divergent branches, not just twelve identical restores.
- Compare plain Cargo with private incremental state, stock Kache adaptive on
  the same compiler settings, verified immutable restore to fresh targets, and a
  combined lifecycle policy (reuse completed outputs on arrival, then retain private
  incremental state only where existing supported behavior permits). Include a
  cold-store arm and a genuinely preseeded local-store arm, count seed/acquisition
  and eviction costs in lifecycle totals, and measure remote transfer only if an
  actual qualified remote store is available. Otherwise mark remote unavailable.
  No redundant check before test unless that is the explicitly matched workflow.
- Report per-agent time to first checked result, edit-to-check/test latency,
  makespan, completed tasks per hour, CPU, sampled peak memory, allocated target
  and store bytes, retention/eviction, hits/misses by cause and actual compile
  counts. Separate cache-eligible compiles, restore costs and noncompile queries;
  distinguish native tests from checked metadata. Verify all arms have the same
  selected outcomes and coverage; preserve failures. Measure the installed Kache
  release/engine/daemon path rather than generalizing R1's local-wrapper numbers
  to newer builds.
- Derive a concrete default candidate and escape hatch for retained vs ephemeral
  worktrees, stable target identity, memory/disk admission and existing GC/liveness.
  Sweep a small set of Cargo/rustc budgets at fixed host capacity; optimize completed
  tasks/hour and latency, not maximum job count. Identify whether direct LLD earns a
  bounded consumer-specific change (XSH's existing test image already uses it).
  Keep all such defaults as proposals until the actual consumer rollout gates pass.

### R2-C — strict native Forge differential (independent qualification prerequisite)

Use R1's [exact native gate and pinned recipe](research/rust-stack-r1.md#reproduction-remaining-work-and-exact-strict-forge-gate),
including host/target distinction, verified consumer image/tool lock and backend
identity. An approved native Linux musl host with enough private scratch/RAM and
normal container capabilities is required; native ARM64 is the required XSH CI
gate. An x86-64 pilot is useful but not a replacement. Coordinate with the main
Forge qualification and fleet CI P0 owners; do not preempt their capacity.
If the consumer has deliberately advanced its approved lock, preserve R1's
historical comparison and record a distinct new baseline with explicit provenance
rather than quietly substituting versions.

Run the bounded Kache protocol differential first, then the actual XSH build-once/
sharded suite and decisive paired edits on the same host with matched profiles,
linkers, flags, tests and CPU budget. Require strict target no-LLVM-fallback,
audit named host-helper exceptions, disable stores/wrappers for initial correctness
and cold controls, then compare qualified warm reuse separately. Keep measured
compiler phases, runtime/size and full failure denominators. Do not use the
previous GNU host plus musl target as a compatible Forge plugin host, or weaken
the suite to fit a guest. If unavailable, record the exact blocker and a minimal
reproducible handoff; stop expanding GNU proxy benchmarks.

### R2 integration and exit

A, B and C are independent until a live joint cache comparison requires C's
qualified backend and A's closed output contract. One coordinator owns the
shared comparison matrix, pins and final decision; one writer per experiment.
Use existing worktrees and budget discipline. Start cheap A/B work while C is
blocked; do not make all progress wait for native hardware. No open-ended
benchmark expansion, new frontend work or cross-repo production changes.

Commit a concise R2 report at `docs/research/rust-stack-r2.md`, linked from this
campaign, with commands, revision/tool pins, measured results, rejected designs,
prototype commits, evidence paths, limitations and a consolidated architecture
decision. Record exact proposed follow-up work for Forge, Kache, Buildlib, XSH
and usr (owners, scope, dependencies, acceptance and rollback), including any
cross-repo roadmap changes as proposed text unless separately authorized.
Classify each item as demonstrated, bounded feasibility, blocked or deferred.
A strategic decision to retain Cargo/rustc and proceed with scoped reuse work is
a valid campaign closure even if native hardware blocks the final integration
proof. Carry that blocker into the existing qualification campaign, not an
indefinite research loop. Do not claim production readiness until each named
consumer qualifies the exact artifact and runtime. Keep all changes on the
research branch; no main merge, release, consumer repin or default change.
