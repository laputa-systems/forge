# MetaISA — semantic architecture and compiler/runtime co-design

**Status:** research plan, not started. Owner authorized experimentation 2026-12-19.
**Canonical plan:** this document on `main`. **Implementation branch:** `research/meta-isa`. **Activation:** manual, independent of production qualification. The fleet roadmap registers the campaign and Crabc's roadmap records its participant scope; this plan owns the detailed gates. On activation, reconcile research-plan changes into the experiment branch without changing the pinned R0 control.
**Decision owner:** fleet owner. One research coordinator owns interfaces, lockfile and integration.

## 1. Thesis and falsifiable questions

Develop a semantic virtual architecture inside Forge that treats x86-64 as a physical implementation, not the fundamental vocabulary of programs. Preserve intent, express execution constraints, synthesize alternative native lowerings, optimize across regions and runtime boundaries, and verify the transformations. Native ELF remains the executable format; the CPU sees ordinary legal x86-64 instructions. No hardware emulation, fictitious registers, or hardware capabilities are implied.

H1: semantics retained past MIR/SSA and joint selection/scheduling/allocation yield material gains over **optimized** Forge and LLVM on held-out fleet workloads. H2: small explicit contracts plus validation yield more trustworthy lowering without degrading normal compilation. H3: a versioned compiler/runtime contract with Crabc admits optimizations and mechanically checkable guarantees impossible or expensive with an opaque libc interface. H4: most expensive search can be amortized offline and reused across programs/CPUs without undermining reproducibility.

Null hypothesis: existing IR, target-aware passes and ABI attributes suffice; a separate semantic machine adds complexity but no net benefit. Actively try to establish this. MetaISA is a research name, not a commitment to an additional IR, public ISA, new language or ABI. Every retained layer needs an ablation showing unique value.

## 2. Boundaries and pinned starting point

Initial source snapshots (2026-12-19; immutable research anchors, not consumer tool locks):

| Repository | Commit |
|---|---|
| Forge | [0dd0b476aa4dc33f1e6c88707c3d848643afab56](https://github.com/laputa-systems/forge/tree/0dd0b476aa4dc33f1e6c88707c3d848643afab56) |
| Crabc | [d783a6435c41f0878d7556039c93f2fdb12867ba](https://github.com/joshuarli/crabc/tree/d783a6435c41f0878d7556039c93f2fdb12867ba) |
| XSH | [bd94e6f0365b196f1c9c794d255b0f2cdd250e51](https://github.com/laputa-systems/xsh/tree/bd94e6f0365b196f1c9c794d255b0f2cdd250e51) |
| Asterinas | [d7237b01bc8532d2c4c003c2c8697563a1b18a45](https://github.com/laputa-systems/asterinas/tree/d7237b01bc8532d2c4c003c2c8697563a1b18a45) |

Use the exact rustc pins in Forge/consumer manifests (producer nightly 2026-11-13; consumer plugin nightly 2026-11-09 where still specified), pinned musl/Alpine inputs, existing Buildlib and consumer receipts. Resolve the actual rustc -Vv and LLVM version, OS images, linker, CPU stepping, microcode, and tool digests into a single research input manifest before benchmarking. If a pinned snapshot cannot build, record the failure and select one reviewed fix for all corresponding controls; never silently move a baseline. No release, production defaults, consumer locks, or new target support changes. Read AGENTS.md and docs/charter.md. Preserve the existing ~8-minute CI bottleneck target; research search and expensive verification are manual/offline, not on ordinary PR CI. Do not block forge-critical-path or Crabc's existing promotion gates; keep the production performance waiver intact.

PR [#8](https://github.com/laputa-systems/forge/pull/8) landed opt-in freestanding integer-only code generation, scalar memory operations and soft-float legalization. Its initial optimizer restriction was O0 because optimization could introduce illegal SIMD. At the anchor audit current behavior and all later corrections before claiming the restriction persists. FRG-3/native compiler-builtins qualification remains owned by the existing critical path. No performance claim against O0 qualifies H1.

Primary research target: native x86-64 Linux/musl userspace on Zen 4, then Zen 5 when a real host is available. Freestanding x86-64 integer-only is a distinct legality profile, not a synonym for generic x86. AArch64 Apple Silicon and native Linux ARM are held-out portability targets; do not implement a second backend before x86 demonstrates value. KVM guest results are a separate tier, not a substitute for native host PMU results. No new JIT, VM, assembler, executable format, dynamic loader, general-purpose allocator, speculative generic libc, new target triple, or compiler frontend rewrite. No upstreamable wins held hostage to the grand design.

## 3. Prior art and what to take from it

Study these specific artifacts; do not vendor complete systems. Papers are the conceptual references; if an executable research donor is actually used, record exact revision, license, toolchain, hashes, local patches and reproducible invocation in the manifest before results. Prefer existing Forge facilities over dependencies. Z3 (SMT-LIB2 via pinned offline CLI) is the initial bitvector solver; optional Lean 4 model/checker only after a bounded pilot. No solver/library dependency in the shipped compiler.

| Reference | Concrete use |
|---|---|
| Adve et al., [LLVA: A Low-level Virtual Instruction Set Architecture](https://llvm.org/pubs/2003-10-01-LLVA.html), MICRO 2003; Lattner & Adve, [LLVM](https://llvm.org/pubs/2004-01-30-CGO-LLVM.html), CGO 2004 | Rich virtual semantics and offline/whole-program optimization; negative control against merely rediscovering SSA. |
| [NVIDIA PTX ISA](https://docs.nvidia.com/cuda/parallel-thread-execution/) | Virtual versus physical ISA, feature profiles; study the separation, not the GPU runtime. |
| Schkufza et al., [Stochastic Superoptimization / STOKE](https://stanfordpl.github.io/stoke/), ASPLOS 2013 | Bounded alternative instruction sequence discovery; start with exhaustive/enumerative search, not stochastic infrastructure. |
| [Ruler](https://arxiv.org/abs/2108.10436), OOPSLA 2021 | Offline rule inference and equality saturation; compare a bounded e-graph only if simple enumeration stalls. |
| [Unison](https://arxiv.org/abs/1804.02452), TOPLAS | Joint scheduling/register allocation; exact small-region oracle to measure heuristic headroom, not whole-program solver. |
| [Cranelift ISLE](https://github.com/bytecodealliance/wasmtime/tree/main/cranelift/isle), [Crocus verification](https://cfallin.org/pubs/asplos2024_veri_isle.pdf), ASPLOS 2024; [ISLE verification work](https://github.com/bytecodealliance/wasmtime/tree/main/cranelift/isle/veri) | Semantic rewrite rules and translation validation against machine semantics; use compact Rust descriptors, not a new DSL initially. |
| Lopes et al., [Alive2](https://pldi21.sigplan.org/details/pldi-2021-papers/5/Alive2-Bounded-Translation-Validation-for-LLVM), PLDI 2021 | Refinement, explicit undefined behavior, bounded proof scope and counterexamples. Alive2 is for LLVM IR, not Forge or arbitrary native bytes. |
| Abel & Reineke, [uops.info / nanoBench / uiCA](https://uops.info/paper.html), [machine data](https://uops.info/) | Latency, throughput, frontend and execution resources; use local Zen measurements, don't import Intel port models as AMD truth. |
| [LLVM LangRef](https://llvm.org/docs/LangRef.html) and [Rust pointer semantics](https://doc.rust-lang.org/std/ptr/) | Allocation families, size/alignment, memory effects and provenance; compare every proposed Crabc fact with existing compiler attributes before inventing a primitive. |
| [CompCert memory model](https://doi.org/10.1017/CBO9781107256552.037), [CHERI](https://www.cl.cam.ac.uk/research/security/ctsrd/cheri/cheri-faq.html) | Memory/provenance and authority as first-class semantics; distinguish static proofs/software checks from architectural enforcement. CHERI is an inspiration, not a claim that software x86 can reproduce its hardware guarantees. |
| Morrisett et al., [From System F to Typed Assembly Language](https://www.cs.cornell.edu/talc/); [Linux Kernel Memory Model](https://docs.kernel.org/dev-tools/lkmm/index.html) | Evidence about machine-level typing and concurrent ordering; do not infer Rust/C ordering from x86 TSO alone. |

## 4. Architecture to test, not pre-build

```text
rustc MIR --> forge-ir (SSA, semantic operations + justified facts)
                   |                     ^
                   |                     | exact Crabc provider contracts
                   v                     | Rust typed APIs / native ABI
        forge-opt (target legality + semantic rewrites)
                   |
                   v
        region selection / existing MInst, virtual registers
                   |  <--- offline measured + validated recipes
                   v
        register allocation / scheduling / direct native encoder
                   |
                   v
             ELF + research evidence --> native CPU
```

Maintain three separate concepts: (a) **legality** (instructions, ABI, effects and machine state permitted), (b) **semantics** (observable results including definedness, memory, errors, traps and ordering), (c) **cost** (CPU-dependent preference among legal equivalent alternatives). No cost model or profile establishes correctness. Preserve the 32-byte IR instruction budget unless measured evidence justifies changing it. Start with side tables/inference and existing operations. Promote a new operation only when it preserves otherwise unavailable useful information and beats a simple rule/attribute control. No extra full-program IR materialization in the first two rounds.

Existing ownership map:
- `forge-ir/src/{inst,types,verify,wire,sidecar}.rs`: semantic forms, validation, serialization/versioning. `forge-interp`: executable oracle for defined inputs and randomized differential tests.
- `forge-codegen/src/{isa,triple,legalize,regalloc,reg,moves}.rs`: capability contract and allocation boundary.
- `forge-opt/src/lib.rs` and existing `alias,fnattr,argfacts,heap2stack,heapfwd,memcpyopt,idiom,smallcopy,vectorize,slp`: reuse existing analysis and transforms; inspect actual code before modifying. Do not duplicate these passes under a new name.
- `forge-x86_64/src/{lib,lower,inst,emit,encode,abi,regs}.rs`: existing machine representation, physical constraints and emitter; extend in place.
- `forge/src/lib.rs`: facade/target selection and legalize pipeline; `rustc_codegen_forge/src/{intrinsics,abi,base,lto}.rs`: facts at source and whole-program visibility. Check for lost semantics at MIR boundary rather than assuming.
- `forge-object`, `forge-tool`: native artifact, evidence and existing content-addressed store. Include legality profile, contract schema/provider digest, recipe digest, CPU feature policy, tool version, profile inputs and optimizer settings in applicable cache/LTO identities; test mismatched/stale inputs and deterministic fallback.

Initial operations: exact-width copy/fill and overlap-safe move as existing primitives with improved facts; carry/borrow and bitfield extraction/deposit; scans and reductions (scalar first); checked arithmetic and bounds; explicit conditions/flags liveness. Memory effects must distinguish ordinary, volatile, atomic, MMIO and potentially faulting accesses. Never widen memory across a proven extent, change fault/overlap behavior, or introduce SIMD where forbidden. Unknown effects are conservative. Use ordinary Rust APIs for any upward exposure.

## 5. Sequence, parallel ownership and decision gates

Coordinator sets up one offline harness, data schema, synthetic IR fixtures and immutable inputs. Existing worktrees and merge mechanism only; one writer per overlapping module. Keep independent lanes running; assign new tasks as dependencies clear. No status-file/heartbeat/merge-queue infrastructure. Small tested commits, docs under docs/research/meta-isa/ once experiments begin (this campaign remains the entry point).

### R0 — baseline and opportunity census (first 2–3 focused work sessions)

Coordinator: pin source and tools, create reproducible fixture manifest, establish compiler/pass timing, byte hashes and baseline matrix. Profiling lane: real XSH parsing/evaluation, allocator churn, string/byte scanning, process-heavy versus pure CPU loops; Crabc copy/fill, allocation/free/realloc and syscall wrapper traces; Asterinas bitmap/page allocation, memory operations and other actual hot paths where native/guest evidence is available. Reuse existing Forge bench/programs and crypto/hash/vector suite. Reserve entire source-level workload families as held-out before mining patterns. Verification lane: inventory verifier, interp, random generators, disassembly and existing no-fallback tests; document unsupported IR/machine effects.

Collect per-phase compilation costs, code size, spills, instruction counts, relevant hardware PMU counters and profile attribution. Measure comparable optimized Forge and LLVM and hand-tuned kernel upper bounds only where semantics match. Report which existing optimizer passes already capture each opportunity. Establish at least three named hot regions with evidence of remaining headroom, or stop/reframe. If kernel compilation is blocked, run synthetic scalar fixtures and record the blocked guest separately.

### R1 — execution contracts and minimal semantic vertical slice (parallel after R0 harness)

Contract lane owns forge-codegen + facade: express target profile and per-function permitted machine state explicitly, separate ABI (integer/soft-float, red-zone/stack/frame, TLS, relocation, unwind, calls, etc.) from CPU feature bits and context (hosted vs freestanding). Audit current freestanding restrictions and builtins separately; bring back legal optimized scalar passes incrementally using positive and negative tests; no hidden FPU/SIMD use in allocatable, implicit scratch, inline asm, helpers or final reachable machine code. Share upstreamable fixes with FRG-3 owner rather than duplicate ownership.

Semantic lane owns forge-ir/interp and forge-opt with coordinator agreement: implement one end-to-end slice for fixed-size exact memory copy/fill and one pure integer carry/bit operation; compare existing IR+facts, ordinary local optimization, and any proposed new semantic form. Verify semantics, IR text/wire round-trip, interpreter, native result, and codegen trace. Existing optimized scalar pipeline is the primary control after qualification. The bare-metal O0-to-O2 gain is a separate baseline improvement, not MetaISA gain.

Verification lane independently creates the definedness/refinement test harness, SMT-LIB bitvector encoding for the pure slice and a bounded byte-addressed memory model for exact copies. Prove simple lowering candidates under named preconditions, model live outputs/flags, clobbers, address validity, alignment, exact access extent and observable traps; reject unknown/timeouts. Verify final encoded bytes or disclose gap between modeled MInst and encoder. Record reproducible proofs/solver output and counterexamples. No concurrency/volatile/FFI proof claims in this slice. G1: two end-to-end operations with executable spec, verified lowering for supported subset, no regressions, demonstrable benefit over simpler representation for at least one, or keep only the ordinary improvement.

### R2 — cost model and offline search (independent after shared fixture + interfaces)

Cost lane owns x86 profiling/calibration tools and data, not core lowering: initially Zen 4 model with measured latency, independent/dependent throughput, bytes/decode and register pressure; compare against local PMU and actual end-to-end performance. Include branch/fusion/flags dependencies, spill/reload and alignment where measurable. Do not model unsupported events as zero. Validate on held-out blocks; compare simple instruction-count model and existing heuristic. Avoid new benchmark machinery where existing fixtures suffice.

Search lane owns offline synthesis scripts/tools (not production compiler): enumerate bounded pure regions (2–8 semantic ops, at most 12 machine ops initially); use existing emitter and independent modeled instructions; search alternatives, filter by legality and proof, then run native benchmarks. Enforce deterministic seeds/ordering/tie break, candidate budget (initial 10k per region, 60s solver/search budget per region; record timeouts), CPU-feature predicates and reproducible recipe catalog. Only pure arithmetic, bounded memory cases with adequate semantics; no arbitrary inline assembly synthesis, concurrency or unmodeled instructions. Compare simple pattern matching, enumeration, optional Ruler-like e-graph after evidence. No solver at build time. Store curated recipes as small reviewable Rust data/rules with proof ID, preconditions and model version; no new general cache service. Integrate with existing deterministic selection. G2: at least 10 independently useful accepted regions across at least 3 workload families, and at least 10% weighted geometric mean speedup on predeclared hot kernels versus tuned Forge; no correctness failure. Count all candidate failures and held-out outcomes, not just winners.

### R3 — region packing and internal ABI (after G1; may parallel R2)

Machine lane owns lower/inst/emit + regalloc coordination: select bounded acyclic hot regions, account for live-in/out registers, fixed registers, flags, branch layout, clobbers and scratch, jointly score selection and schedule with register-pressure estimates. Compare current sequential pipeline, selection-only, scheduling-only, joint approach, and bounded exact oracle for very small blocks. No global solver in production path. Prove any replayed sequence in final context; preserve unwind/CFI, stack alignment and all ABI obligations. If lower-bound oracle reveals no meaningful gap, stop rather than rewrite the allocator.

Separate internal-ABI pilot after closed-world LTO inventory: identify non-exported, non-address-taken direct-call functions, excluding inline asm, callbacks, signals, unwind-sensitive or externally reachable symbols. Compare existing inlining, tailcalls and ordinary call elimination against a small alternate register/clobber convention for a sealed internal call graph; thunks/ordinary ABI at boundaries, disassembly and ABI negative tests. Keep conventional C/Rust ABI at every external boundary; no broad custom ABI. G3: statistically robust incremental gain over R2 with no codegen slowdown beyond budget and independent ABI validation.

### R4 — Crabc semantic runtime (first fixture can start during R1)

See section 6 for contract design. Crabc lane owns a separate experimental branch/worktree in Crabc, Forge coordinator owns the schema and recognition; no production Crabc change. Start with synthetic provider + copy/fill extent, then bind to actual owned product using existing provider receipt. Next allocator/freshness/layout effects and a typed Rust facade operation, only where XSH profiles show need. No allocator replacement or general libc expansion. Independently test safety and performance with matched compiler/runtime matrix. G4: at least one material real-consumer win attributable specifically to the contract (>=5% on a representative workload, or >=10% fewer dynamic allocation/copy operations with a meaningful end-to-end effect), and one new mechanically checked semantic invariant across an actual runtime boundary; negative substitution/mismatch controls must reject or degrade conservatively. A soundness improvement with negligible performance may be separately retained if justified. No mandatory Crabc promotion.

### R5 — integration, portability, and verdict

Re-run exact XSH release-shaped static artifacts with existing no-target-fallback and owned link receipts. Reuse Crabc native suites and XSH promotion skip policy; do not revise their gates. Replay exact userspace bytes on paired Linux/Asterinas and run the existing guest/PID1/lifecycle gates where available. Keep userspace and kernel compiler experiments orthogonal. Only after x86 gate, port two operations and one contract to AArch64 with native execution; no assumption that Zen gains transfer. Ensure two fresh builds identical; compare store-on/off outputs, LTO round-trip, schema/recipe/CPU mismatch, cold and warm compilation separately. Produce a ranked decision: GO for narrow upstreamable transforms, GO for MetaISA as internal architecture, continue bounded research, or NO-GO with deletion plan. Independently judge Crabc track. Any production promotion requires owner approval plus existing critical-path qualification.

## 6. Crabc: make the runtime a semantic participant

Crabc's current roadmap already makes it a consumer-owned static userspace runtime, with `crabc-rs` typed API, Rustix libc routing, owned static provider/link receipts, scoped copy/fill work and allocator plans. Extend this, don't invent a second libc. Crabc belongs in userspace on the Linux/Asterinas ABI; don't link a userspace libc into the Asterinas kernel. Share the abstract semantics and compiler proofs, not address-space authority or ABI. Kernel contracts have their own provider and execution profile.

The interesting upward interface is a **closed-world contract** between compiler and selected runtime. Forge knows which implementation will actually link, not simply a function named malloc/memcpy. Crabc specifies its observable behavior and emits a versioned contract identity; Forge can use facts only when proven, selected and bound to actual providers. XSH/Rustix continues using normal APIs; ordinary C ABI and other compilers must still work. Prototype an allowlisted static provider manifest and existing Rust intrinsic/known-call hooks before inventing new rustc syntax or a public ABI. Use an artifact/link-time final check, not a post hoc assertion: if optimization assumed an exact provider and it cannot be established, fail the link or recompile conservatively, never run silently optimized code with the wrong runtime.

| Contract family | Candidate fact / optimization | Required scope and caveats |
|---|---|---|
| Exact memory | valid extent, known nonoverlap/alignment, initialized written bytes; choose scalar/SIMD/native copy or inline | distinguish memcpy/memmove, zero length, page boundary, aliasing and faults; no widening without proof; no changing volatile/atomic behavior |
| Allocation | successful fresh allocation, layout/alignment, matching allocator family, explicit lifetime/realloc invalidation | failure/OOM behavior, zero-size Rust vs C semantics, initialization, thread safety, errno and observable allocation effects; no pointer-identity or resource-observation assumption |
| Lifetime | non-escaping private temporary may reuse storage or be stack allocated | show nonescape and legal elimination; compare existing heap2stack/heapfwd and LLVM attributes; reject FFI escape, address observation, unwinding and mismatched frees |
| Runtime calls | known effects/clobbers, leaf calls, exact return/error semantics | preserve errno, cancellation, signals, TLS, unwind, external hooks and observable I/O; no general syscall purity claims |
| Typed resources (later) | owned vs borrowed fd, explicit transfer, scoped arena or allocation token | Rust-side checks and narrowly verified boundary; fd reuse, dup/shared file descriptions, fork/exec, close, raw descriptors and concurrent races prevent global uniqueness claims |

For first allocation experiment: use ordinary sized/aligned Rust allocation interface (or existing Crabc facade where applicable); bind compiler facts to exact Crabc provider; specialize successful fixed layout path, compare normal LTO/inlining and existing allocation optimizations; check equivalent failure handling. A combined allocation/init operation is permitted only when no intervening observable effect can distinguish it. No invisible allocator-family change. Avoid promising zero-cost safety: static facts can eliminate redundant checks only where proven; dynamic checks remain where necessary.

Guarantee ladder:
1. **Structural:** verifier rejects incompatible operations/profiles; proof and cache identity bind to compiler, schema, CPU policy and provider.
2. **Local semantic:** machine-checked refinement for a finite supported lowering subset, including preconditions and live machine state. Differential tests are evidence, not proof.
3. **Boundary:** prove or test exact copy extent, alignment/freshness, matched deallocation or other narrowly named runtime invariant; link evidence establishes implementation identity, not truth of its semantics. Obtain semantic evidence for actual Crabc implementation and verify contract consumers; opaque/native/asm paths remain explicitly trusted boundaries.
4. **Optional checked profile:** if a concrete invariant cannot be discharged statically, measure explicit software checks/shadow metadata in a bounded fixture; label overhead and coverage. No blanket temporal/spatial memory safety, untrusted-code isolation, or CHERI-equivalent enforcement on conventional x86. Full memory model, async signals, atomics, inline asm, foreign code and DMA/MMIO remain distinct proof obligations. No default hardening regression.

For formal work, first independently model a pure bitvector op and exact memory copy; use SMT for bounded refinement and Lean only for a small executable specification/theorem that can be replayed offline and adds confidence beyond testing. Explicit trusted computing base: rustc lowering and frontend assumptions, Forge analyses/verifier, semantic models, solver/checker, encoder validation, assembler/FFI, runtime and OS/hardware. Keep proof status `proved-under-assumptions`, `bounded-validated`, `differential-tested`, `unverified`, `unsupported` separate. Never equate a solver timeout or a link receipt with proof.

## 7. Benchmark and evaluation protocol

Freeze the following controls before experiments. For each cell only change the named factor. Where a control is infeasible, report blocked; do not substitute a different workload or toolchain.

- A: optimized LLVM + stock musl; B: optimized Forge + stock musl; C: optimized Forge + MetaISA + stock musl.
- D: optimized LLVM + Crabc; E: optimized Forge + Crabc; F: optimized Forge + MetaISA + Crabc with contracts disabled; G: same with contracts enabled. Match allocation routing/profile/source as closely as possible; the provider change is separately measured. If LLVM cannot consume an internal experimental API, compare a standard API with equivalent semantics, document the boundary, and never claim a direct comparison where invalid.
- For kernel: LLVM versus legal optimized Forge versus MetaISA on same Asterinas revision, guest configuration, compiler-builtins provenance, CPU features and workloads. Vary only kernel compiler; hold exact userspace constant. Separately vary userspace on fixed kernel. O0 is diagnostic only. Use existing paired boot/guest harness.
- Ablate facts, recipe search, cost model, joint region optimization and ABI separately; use identical test sets and compare against tuned simple heuristics. Report interactions, not additive percentage claims.

Run on isolated native hosts (no concurrent build/bench workers, pin cores/NUMA, record SMT, frequency/governor, temperature, microcode, PMU access and mitigations). Use randomized paired/interleaved order, warmups, >=15 pairs per short benchmark and >=7 per expensive workload, increase repetitions for noisy results. Report raw samples, paired ratios, median, geometric mean across predeclared equal-weight families, bootstrap 95% CI, p95 where enough data exists; do not claim tail estimates from seven samples. Require improvement above noise and confidence intervals excluding no gain for accepted primary claims. Capture output hashes, ELF text size/total binary size, relocations, actual executed codegen provider, disassembly, phase timing, peak RSS, cycles/instructions and supported branch/cache/frontend/spill proxies. Native PMU only where reliable; report unavailable counters. Measure allocation count/bytes, syscalls and actual copies as separate attribution. Record cold/warm build and cache-hit times separately; no cache hit masquerading as a compiler win. Compare CPU feature levels equally; no AVX-512 advantage over a deliberately restricted control.

| Metric | Initial continuation gate | Stretch goal (not forecast) |
|---|---|---|
| Hot kernel geometric mean vs tuned Forge | >=10% throughput gain | 30% |
| Held-out kernels vs tuned Forge | >=5% gain, no >3% unexplained regression | 15% |
| XSH end-to-end CPU-dominated suite | >=5% throughput gain across declared family mix vs tuned Forge | 20% |
| XSH real mixed suite | no >2% unexplained regression | 10% gain |
| Asterinas workload suite (when qualified) | >=5% gain on named workload family, no correctness regressions | 15–25% |
| Crabc contract ablation G vs F | >=5% representative workload gain OR meaningful attribution + separate proven invariant as R4 | 15% |
| Text size | no >3% suite-wide growth unless explicit performance trade accepted | 10–20% reduction |
| Default compile wall / peak RSS, clean build | <=5% regression each; normal MetaISA-disabled path <=2% noise band | no measurable overhead |
| Determinism | byte-identical across two fresh builds per qualified profile; correct cache separation | same bytes across supported equivalent hosts |
| Correctness | zero unexplained semantic/ABI/provider differences; all new promoted recipes validated within explicit proof scope | broader machine-checkable coverage |

Percentages are research targets relative to the stated baseline, not existing results or requirements imposed on production Crabc. Report speedup as baseline time / candidate time, throughput gain as (speedup - 1)*100; report time reduction separately. Also report LLVM-relative values even if Forge beats LLVM already. Strong GO for MetaISA architecture requires incremental held-out and real-workload benefit over ordinary optimizations, at least one validated operation family and meaningful compiler/runtime evidence. A performance miss with real proof benefit can justify a narrow correctness-only feature, not an architecture-wide rollout. Explicit NO-GO if only O0 comparisons, synthetic wins, overfit recipes, opaque unsound assumptions or unacceptable compile cost. Repeatedly simplify.

## 8. Required deliverables and initial execution

At activation, produce the locked manifest, R0 report, existing-source/optimization map, runnable baseline fixture and explicit blocked list first. Parallelize the semantic, validation, cost and Crabc synthetic-provider pilots immediately after agreeing on shared fixtures. The coordinator integrates one verified end-to-end slice before broadening. One owner for each overlapping module; route production fixes to existing owners. At each gate, save commands, raw samples, hashes, counterexamples, proven vs tested scope, ablations and next decision in the research branch. Keep bulky evidence in the fleet's existing artifact mechanism with hashes, not checked-in binaries.

First checkpoint: R0 + R1 minimal vertical slice, a pure integer and exact memory operation, native x86 comparison, cost-model calibration sketch, one synthetic Crabc identity negative test, and explicit GO/NARROW/STOP. Then R2/R3/R4 as bounded experiments; authorize no open-ended swarm or release. Do not declare success based on a plan, a compile, an IR dump, or a cross-built ELF.

Long-term option only after evidence: a stable semantic operation vocabulary shared by Forge and Crabc, independently verifiable lowering recipes and an offline feedback loop from fleet profiles. Add new operations because they preserve useful semantics, not because a particular application has a fashionable pattern. Keep the physical architecture abstract, preserve native deployment, and prefer the smallest architecture that actually wins.

## Hardware-backed memory tagging (MTT / MTE)

Independent follow-up hypothesis, owner requested 2026-12-19: see
[the bounded memory-tagging research brief](research/meta-isa-memory-tagging.md).
MT0–MT4 are parked pending the availability of verified specifications and an
executable target; do not reopen R2/R3 or exact-copy contracts on this basis.
Existing R0–R5 evidence, thresholds, and production approval boundaries remain
unchanged. A conventional target feature and runtime/OS integration is a valid
result; no separate MetaISA architecture is required.
