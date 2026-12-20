# Hardware-backed memory tagging research (MTT / MTE)

**Status:** owner authorized roadmap addition 2026-12-19; implementation parked pending explicit activation and executable architectural support. Independent of the current MetaISA optimization experiments, Crabc promotion, and Asterinas qualification. No new IR, allocator rewrite, ISA implementation, or production hardening default is authorized by this entry.

## Primary-source register

Snapshot observed 2026-12-19:

- [x86 Ecosystem Advisory Group MTT repository](https://github.com/x86ag/mtt/tree/3a727a838c0376b1a11eeeb85dce79e7432ed8e5), commit `3a727a838c0376b1a11eeeb85dce79e7432ed8e5`.
- [Converged baseline architecture specification (PDF)](https://github.com/x86ag/mtt/blob/3a727a838c0376b1a11eeeb85dce79e7432ed8e5/doc/x86-mtt-arch-spec.pdf), Git blob SHA-1 `6846cbd9514e6932c2ef7c50c8a6dbb5dcd3e97a`, 814190 bytes. Blob ID identifies Git's framed object, not a SHA-256 of the PDF.
- [Intel processor supplement](https://cdrdv2.intel.com/v1/dl/getContent/935375) (publisher link, unpinned content revision).
- [Intel announcement, 2025-10-13](https://www.intel.com/content/www/us/en/newsroom/news/client-computing/chktag-x86-memory-safety.html).
- [Arm ELF memory-tagging ABI](https://github.com/ARM-software/abi-aa/blob/main/memtagabielf64/memtagabielf64.rst) and [Linux arm64 MTE interface](https://github.com/torvalds/linux/blob/master/Documentation/arch/arm64/memory-tagging-extension.rst) (comparators, not x86 specifications).

The upstream index lists the AMD supplement and LLVM patches as forthcoming. Neither an available MTT-capable processor nor a conforming emulator was established here. The common PDF and Intel supplement could not be fetched into the research environment; no PDF text, instruction encodings, tag widths, register layouts, fault semantics, or PDF license were verified. The repository exposes no declared license in its metadata. Do not present these notes as a transcription or substitute specification. At activation, retrieve both documents directly, record version/date, content SHA-256, source URL and redistribution terms; use text-layer extraction first, OCR only for image-only pages, preserve page boundaries and review tables/diagrams against rendered pages. Archive full PDF/plaintext only with permission; otherwise retain independently authored notes and provenance. Pin the Arm comparators at that time as well.

## Why this matters

The public architecture announcement describes hardware-assisted memory tagging for both Intel and AMD x86, with per-instruction control of checking and tag storage in virtual memory. This could help detect invalid accesses in native runtimes, kernels and mixed-language software. Arm MTE is a useful concrete prior art, not a guarantee that x86 has equivalent behavior.

Hypothesis MT-H: a compiler/runtime/OS contract can preserve the desired hardening coverage with less overhead than indiscriminate checking, or deliver stronger coverage at the same cost. Falsify against conventional compiler instrumentation and existing allocator/OS features first. Memory tagging is not complete memory safety, a bounds capability, or a proof of pointer provenance; finite tags, reuse, unchecked accesses, same-tag regions and mixed boundaries constrain guarantees. Never disable a check solely because code originates in a memory-safe language.

## Sequenced, bounded work

| Stage | Owner and evidence |
| --- | --- |
| MT0 — provenance and feasibility | Forge coordinator verifies specs, license, upstream compiler and OS status, emulator/hardware feature discovery, and exact supported targets. Record unsupported features and stop if no executable target is available; a source-level audit may still be useful. |
| MT1 — runtime boundary audit | Crabc maps allocation/free/realloc, alignment and layout, pointer/int conversions, foreign and syscall boundaries, and the XSH allocator's real ownership. Identify one concrete consumer and compare against ordinary allocator and compiler mechanisms; no new public API without a named need. |
| MT2 — executable control | Asterinas identifies feature negotiation, mapping/tag storage lifecycle, fault delivery, process/thread context, kernel/user transitions, sharing and virtualization requirements from the verified specifications and upstream OS work. Start with an isolated userspace fixture on a conforming target; an Arm MTE experiment is a separate comparator, not MTT qualification. |
| MT3 — compiler pilot | Forge uses existing IR and target-feature paths where sufficient; model checked memory operations and validate the supported subset against an independent executable reference and native/emulated outcomes. Check removal is permitted only for a precisely stated invariant with an explicit trusted boundary and independent proof; prefer preserving checks if unsure. Compare a simple instrumentation/attribute control before introducing any semantic operation. |
| MT4 — narrow consumer evaluation | Pair matched ordinary and hardened builds of one representative XSH/Crabc workload; keep provider, source, compiler options and host constant. Independently measure kernel/userspace effects; exercise exact artifacts on supported hosts only. Separate hardware, emulator and model evidence. |

MT0–MT1 may be reviewed from sources independently; MT2–MT4 require a verified executable target and owner activation. Prefer existing Lean/SMT and differential-test facilities; no general memory model, proof framework or extra runtime dependency as a prerequisite. Keep verified production paths unchanged, especially fallback behavior and feature/cache separation. Do not claim that a software shadow model reproduces hardware or that Arm support qualifies x86.

## Acceptance and decision

- Positive cases preserve defined behavior; negative tests exercise intended fault/diagnostic behavior on isolated owned fixtures. Include allocation lifecycle, supported pointer operations and mixed runtime boundaries; document exclusions and exact coverage, and keep unsupported profiles off by default.
- Independently validate any optimization that removes a check. No unexplained behavioral differences, silent fallback to weaker protection, or security claims beyond the demonstrated scope.
- Record end-to-end latency/throughput, retired instructions/cycles, memory/tag overhead, text bytes, compile time/RSS, and reproducibility on matched builds; separate native and emulated measurements. Compare checks enabled/disabled only for identical workloads and explicitly report coverage differences. Report raw results and host qualification. Do not impose invented performance budgets or relax existing production gates.
- GO only for a concrete supported consumer with independently validated coverage and measured net benefit versus simpler alternatives; NARROW for a useful audit, executable model or specific hardening improvement; STOP if hardware support, scope, cost or evidence is insufficient. Owner approval and normal qualification are separate prerequisites for production promotion.

This track is not a reason to revive R2/R3, reopen the rejected exact-copy contract, or require MetaISA as a distinct architecture. A conventional Forge target feature plus ordinary Crabc and OS support is a valid outcome.
