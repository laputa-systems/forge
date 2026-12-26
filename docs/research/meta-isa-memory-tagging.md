# Hardware-backed memory tagging research (MTT / MTE)

**Status:** MT0–MT2 ran 2026-12-20 with verdict NARROW (emulator-only Arm MTE comparator; no x86 MTT target exists); MT3–MT4 parked. Independent of the current MetaISA optimization experiments, Crabc promotion, and Asterinas qualification. No new IR, allocator rewrite, ISA implementation, or production hardening default is authorized by this entry.

## Primary-source register

Snapshot observed 2026-12-19:

- [x86 Ecosystem Advisory Group MTT repository](https://github.com/x86ag/mtt/tree/3a727a838c0376b1a11eeeb85dce79e7432ed8e5), commit `3a727a838c0376b1a11eeeb85dce79e7432ed8e5`.
- [Converged baseline architecture specification (PDF)](https://github.com/x86ag/mtt/blob/3a727a838c0376b1a11eeeb85dce79e7432ed8e5/doc/x86-mtt-arch-spec.pdf), Git blob SHA-1 `6846cbd9514e6932c2ef7c50c8a6dbb5dcd3e97a`, 814190 bytes. Blob ID identifies Git's framed object, not a SHA-256 of the PDF.
- [Intel processor supplement](https://cdrdv2.intel.com/v1/dl/getContent/935375) (publisher link, unpinned content revision).
- [Intel announcement, 2025-10-13](https://www.intel.com/content/www/us/en/newsroom/news/client-computing/chktag-x86-memory-safety.html).
- [Arm ELF memory-tagging ABI](https://github.com/ARM-software/abi-aa/blob/main/memtagabielf64/memtagabielf64.rst) and [Linux arm64 MTE interface](https://github.com/torvalds/linux/blob/master/Documentation/arch/arm64/memory-tagging-extension.rst) (comparators, not x86 specifications).

The upstream index lists the AMD supplement and LLVM patches as forthcoming. Neither an available MTT-capable processor nor a conforming emulator was established here. See the [Forge MTT archive and technical index](references/mtt/README.md) for both revision 1.0 PDFs, hashes, redistribution conditions, local extraction and page-level references. Recheck upstream and pin the Arm comparators at activation.

Rechecked 2026-12-20: `x86ag/mtt` HEAD is still `3a727a838c0376b1a11eeeb85dce79e7432ed8e5`, its `README.adoc` still lists the AMD supplement and LLVM compiler patches as forthcoming, and both archived PDFs still match their recorded hashes. The Arm comparators are now pinned: the Arm ELF memory-tagging ABI at `ARM-software/abi-aa` commit `353c2f249a16e6d42e9dae15e78ea148dc6e5349` (`memtagabielf64/memtagabielf64.rst`), and the Linux arm64 MTE interface at `Documentation/arch/arm64/memory-tagging-extension.rst` from the Linux 7.3.10 tree (last upstream change `fdb9ebc7fb7788b8371fbef6c17dc5c8291e1429`). Executable evidence lives in [research/memory-tagging/README.md](../../research/memory-tagging/README.md).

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

MT0–MT2 ran 2026-12-20 against the Arm MTE comparator only; MT3–MT4 remain parked (see the record and verdict below).

## MT0–MT2 execution record (2026-12-20, emulator only)

All executable evidence here is **emulator-only** (qemu 11.1.4 TCG on an
x86_64 musl host) and uses Arm MTE as a comparator. No physical tagged
hardware, x86 MTT processor or conforming x86 MTT emulator was available, and
no timing observed under emulation is performance evidence. Artifacts, pins
and reproduction commands are in
[research/memory-tagging/README.md](../../research/memory-tagging/README.md).

### MT0 provenance, upstream status and executable targets

| Source | Pin / check (2026-12-20) | Result |
| --- | --- | --- |
| x86 MTT upstream | `x86ag/mtt` HEAD `3a727a838c0376b1a11eeeb85dce79e7432ed8e5`; `README.adoc` | Unchanged since 2026-12-19; AMD supplement and LLVM compiler patches still "Coming soon"; no newer spec |
| LLVM | `llvm/llvm-project` main `0960d36bdda9a1f4b364e907cdc80ae55d80316d` (2026-12-20); latest release 23.1.8 | `llvm/lib/Target/X86/X86.td` (blob `b83cd4953800bcff4177564fde2e59426d5ec104`) and `X86InstrInfo.td` (blob `dfeb83a88e6420e77f57aa989379f431a4095dcb`) define no MTT/ChkTag feature, instruction or encoding (only LAM `FeatureTaggedGlobals` mentions a tag); commit search for `ChkTag`: 0 |
| GCC | gcc-mirror `master` `62cf867de1fe0c3991efe36c5d3b52666897c41b`; current release 16.2 | `gcc/config/i386/i386-options.cc` has no mtt/chktag option; GCC 16 changes have no MTT/memory tagging entry; commit search for `ChkTag` and `"memory tagging" x86`: 0 |
| Linux (x86 MTT) | `torvalds/linux` master `1e61db4fe7c354e8414e0ea90424301678ab0d41` (2026-12-20); Linux 7.3.10 tree | `arch/x86/include/asm/cpufeatures.h` has no MTT/MEMTAG/TAGGED feature; Linux 7.3.10 `arch/x86` and `Documentation` contain no `MTT`/`MTT_HI`/`MTT_LO`; commit search for `MTT_HI` and `"memory tagging technology"`: 0 |
| Linux (Arm MTE comparator) | Linux 7.3.10 | `arch/arm64/include/uapi/asm/hwcap.h:96` `HWCAP2_MTE (1 << 18)`, `:100` `HWCAP2_MTE3`, `:147` `HWCAP3_MTE_STORE_ONLY`; `include/uapi/linux/prctl.h:244-258`; `Documentation/arch/arm64/memory-tagging-extension.rst`; kselftests in `tools/testing/selftests/arm64/mte` |
| QEMU | 11.1.4-r1 (Alpine) | `qemu-system-aarch64 -machine virt,help` exposes `mte=<bool>`; `qemu-system-x86_64 -device max-x86_64-cpu,help` (532 properties) has no mtt/tag property, and no x86 MTT emulator is established |

Exact executable targets available:

| Target | Status | Evidence |
| --- | --- | --- |
| `qemu-system-aarch64` 11.1.4, `-machine virt,mte=on -cpu max -accel tcg`, Linux 7.3.10 guest | Works and enforces tag checks | MT2 below; guest `/proc/cpuinfo` features include `mte mte3`, `AT_HWCAP2=0x1ffb817807fffff` with `HWCAP2_MTE` bit 18 set |
| `qemu-aarch64` 11.1.4 `-cpu max` (linux-user) | Works for the tag-check probe | `probe-qemu-user/probe.S` mismatched tag raises SIGSEGV (exit 139); `control.S` exit 3 |
| `qemu-aarch64` 11.1.4 `-cpu cortex-a72` | MTE unavailable | `PR_SET_TAGGED_ADDR_CTRL` refused (exit 4) |
| x86 MTT hardware / emulator / compiler / OS | None available | table above |

### MT1 tagged-allocation probe

Crabc could not build the AArch64 static sysroot on this x86_64 host: the brief's
`/home/josh/repos/laputa-systems/crabc` path does not exist (the checkout is
`/home/josh/repos/crabc`, commit `698326a350479eab39de7b1e5bc2ea59eda03532`),
`scripts/build_owned_sysroot.py` requires native Linux/AArch64 (`assert_native_target`),
the ctrs arm64 devbox engine is absent, and `docker --platform linux/arm64`
cannot execute here. The probe was therefore built with clang against a pinned
musl 1.2.6 AArch64 sysroot and uses a minimal tagged allocator, not Crabc's or
XSH's allocator.

In the system guest the probe passes 14/14 cases: allocation tag publication and
read/write, adjacent distinct tags, use-after-free on read and write, overflow
read/write into the next allocation's granule, realloc in place and moving
realloc (contents preserved, old pointer faults), free/reuse with a new tag,
tagged pointer across the `write` syscall boundary, and the expected
non-detection of a same-granule overrun. Tag mismatches raise `SIGSEGV` with
`si_code=SEGV_MTESERR` (9).

### MT2 system-guest control

`research/memory-tagging/run-system.sh` builds Linux 7.3.10 (SHA-256 pinned),
its `tools/testing/selftests/arm64/mte` (static, from the same tarball), the
probe, and a minimal initramfs, then boots
`qemu-system-aarch64 -machine virt,mte=on -cpu max -accel tcg` with
`CONFIG_ARM64_MTE=y`. Result: 10/10 tests exit 0 (`probe` plus nine kselftests).
`check_prctl` skips 3 store-only cases and `check_mmap_options` skips 36
`HWCAP3_MTE_FAR` cases because qemu 11.1.4 `-cpu max` advertises neither
extension; all executed cases pass.

### Where x86 MTT differs from Arm MTE

Page references are one-based PDF pages of the archived x86 specifications;
Arm MTE line numbers are from the pinned Linux 7.3.10 comparator documents.
The tag-bit, MTT_LO field and #TV facts were spot-checked against rendered
pages 17 and 22 of B. MTT is a different architecture, not a variant of MTE.

| Topic | x86 MTT (baseline B, Intel supplement I) | Arm MTE comparator | Difference that matters |
| --- | --- | --- | --- |
| Tag width and placement | 4-bit tag in bits 60:57 of a Data-LA; address masking replicates bit 56 over bits 60:57 before canonicality checks (B §3.1.4.1 p11, §3.1.4.6 p22) | 4-bit logical tag in bits 59:56 of the virtual address, compared with a 4-bit allocation tag (Linux arm64 MTE doc lines 18–21; Arm ELF ABI lines 313–318) | Same width, different bit positions and masking rule; tag encodings and ABIs are not interchangeable |
| Granule | 16-byte or 64-byte granule configured per half of the linear address space by `MTT_LO`/`MTT_HI` `64B_GRANULARITY` (B §3.1.4.1 p12, §3.1.4.4 pp17–18) | Fixed 16-byte tag granule (Linux doc line 19; Arm ELF ABI line 313) | MTT offers a 4× coarser granule in one half; Arm has only 16 bytes |
| Check modes | Per-half MSR `MODE`: `DISABLED` / `UNCHECKED` (masking only) / `STORE_ONLY` / `LOAD_AND_STORE` (B pp17–18, §3.1.4.5 pp20–21); instruction-granular opt-in via `{ct}` prefixes and standalone checks (B p12, §3.1.4.14 p28); high-address checks only at CPL<3 (p21); 64-bit mode only, NOPs on legacy CPUs (p20) | Hardware checks every access to a tagged mapping; per-thread ignore/sync/async/asymmetric via prctl (Linux doc lines 65–90) and `PSTATE.TCO` opt-out (lines 101–106); optional store-only extension `HWCAP3_MTE_STORE_ONLY` (kernel `elf_hwcaps.rst:441`, `prctl.h:258`), absent in qemu 11.1.4 `-cpu max`; no per-instruction elision | MTT selects checks in the instruction stream (compiler-elidable, pay-as-you-go); Arm checks all accesses to tagged mappings under thread-wide modes |
| Tag storage | Software-maintained linear tag tables in linear memory, one per half of the address space; base in `MTT_LO`/`MTT_HI` `TABLE_BASE`[12:8]; one byte per two granules, nibble selected by address bit 4 or 6, high-half nibble inverted; reservation 1/32 (16 B) or 1/128 (64 B) of the half space (B §3.1.4.1 pp12–15, §3.1.4.4 pp17–19); WB/WT mapping required; optional tag cache invalidated by `INVTAG` or cache-line invalidation, not `CLWB` (B pp25–27, §7.7 pp66–68) | Per-granule allocation tags held in physical memory by hardware (Normal-Tagged); software changes them with tag store instructions and reads them with `LDG`/ptrace; initial tags are 0 and preserved on COW (Linux doc lines 42–44, 193–198, 240–247; kselftest `mte_helper.S` lines 53–87) | MTT tag memory is ordinary linear memory that software can map, alias or leave stale; Arm tags are not software-addressable except through tag instructions |
| Fault delivery | Dedicated `#TV`, vector 22, fault class, benign, error code `TVEC` with `PTR_TAG` and `MEM_TAG` that must differ (high-address `MEM_TAG` inverted from the table) (B §3.1.4.8 pp22–24); FRED event data or VM exit reports the faulting Data-LA granule base (64 B, extended by [5:4] for 16 B) (pp23–24); tag-table page faults raise `#PF` with `PFEC.TAGRD` bit 8 and CR2 = Tag-LA (p22); `#GP`/`#SS` if a checked range crosses a linear half (p42) | Synchronous mismatch: SIGSEGV, `si_code=SEGV_MTESERR`, `si_addr` = fault address; async: `SEGV_MTEAERR`, `si_addr=0`; asymmetric read-sync/write-async (Linux doc lines 65–80); kernel accesses to user memory are not checked in NONE/ASYNC mode and only best-effort in SYNC (lines 111–117) | MTT has a distinct exception vector and error code and pages tag-table accesses like data; Arm rides on ordinary data-abort/SError semantics with no software-visible tag faults |
| Instructions | `{ct}` prefix(es) on almost all memory-accessing instructions (including `REP MOVSB`/`STOSB` with ES/REX.B), `CHKLDTAG`/`CHKSTTAG` m8..m512, `CHKLDTAGR`/`CHKSTTAGR` r64,m64 (NOP-space encodings) (B p12, §3.1.4.14 p28, p36, p52, §7.3–7.6 pp58–65); `LODTAGINS` loads a tag into bits 60:57 (pp31, 69–70); `INVTAG` (pp31, 66–68); `BEXT`/`BINS` (BMI3) (p12) | Tag-manipulation instructions (`IRG`, `GMI`, `ADDG`, `SUBG`, `STG`, `STZG`, `ST2G`, `STGM`, `STZGM`, `LDG`, `LDGM`, `DC GVA`/`DGZVA` in the Arm architecture); ordinary loads/stores perform the comparison. Comparator docs/tests exercise `IRG`, `GMI`, `LDG`, `STG`, `STZG`, `ADDG` and `MSR TCO` (kselftest `mte_helper.S` lines 27–127; `probe-qemu-user/probe.S`) | MTT has explicit non-accessing check instructions and prefixes; Arm checks as a side effect of tagged accesses and its instructions materialise tags and tag memories |
| Discovery and configuration | CPUID leaf 7 subleaf 1 ECX[6]; CR4.MTT bit 33; thread-scoped MSRs `MTT_LO` (6E8h, low addresses, context-switchable) and `MTT_HI` (6E9h, high addresses/supervisor, expected fixed); reserved-bit writes fault (B §3.1.4.2–4 pp16–19) | `ID_AA64PFR1_EL1.MTE`; `HWCAP2_MTE` bit 18; `PROT_MTE` (0x20) mapping attribute via mmap/mprotect; prctl 55/56 tagged-address control; `PSTATE.TCO` (Linux doc lines 29–52, 101–106, 271–290; kernel `hwcap.h:96`) | x86 has no per-mapping `PROT_MTE` equivalent: tag tables live in the address space and enable state is a per-thread MSR, so the OS must context-switch `MTT_LO` and manage table mappings and invalidation |

Intel-specific VMX rules (guest/host `MTT_HI` VMCS fields and load controls,
CR4 fixed bits, EPT violation qualification bit 17 for tag-loads, `#VE`
reporting, migration ordering; I §§3.1.1–6 pp7–9, §3.1.6 p9, §3.2.3 p10) have
no Arm MTE comparator analogue and remain unvalidated.

### Verdict: NARROW

No x86 MTT-capable processor, conforming x86 MTT emulator, compiler support
(LLVM/GCC) or Linux x86 MTT support exists as of 2026-12-20, so GO is
impossible and MT3–MT4 stay parked. The work is a useful audit and an
executable emulator-only comparator model, which is NARROW under the
decision rule above: keep the pinned specification index, the MTT-vs-MTE
diff, and the Arm MTE control fixture for future comparison; do not start
compiler, Crabc, IR or Asterinas changes, do not claim MTT qualification, and
revisit only when a conforming executable x86 MTT target (hardware or
emulator) plus toolchain and OS support exists alongside a named consumer and
measured net benefit against simpler mechanisms.

## Acceptance and decision

- Positive cases preserve defined behavior; negative tests exercise intended fault/diagnostic behavior on isolated owned fixtures. Include allocation lifecycle, supported pointer operations and mixed runtime boundaries; document exclusions and exact coverage, and keep unsupported profiles off by default.
- Independently validate any optimization that removes a check. No unexplained behavioral differences, silent fallback to weaker protection, or security claims beyond the demonstrated scope.
- Record end-to-end latency/throughput, retired instructions/cycles, memory/tag overhead, text bytes, compile time/RSS, and reproducibility on matched builds; separate native and emulated measurements. Compare checks enabled/disabled only for identical workloads and explicitly report coverage differences. Report raw results and host qualification. Do not impose invented performance budgets or relax existing production gates.
- GO only for a concrete supported consumer with independently validated coverage and measured net benefit versus simpler alternatives; NARROW for a useful audit, executable model or specific hardening improvement; STOP if hardware support, scope, cost or evidence is insufficient. Owner approval and normal qualification are separate prerequisites for production promotion.

This track is not a reason to revive R2/R3, reopen the rejected exact-copy contract, or require MetaISA as a distinct architecture. A conventional Forge target feature plus ordinary Crabc and OS support is a valid outcome.
