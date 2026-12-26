# Memory-tagging research artifacts (Arm MTE comparator)

[Research brief and MT0–MT2 record](../../docs/research/meta-isa-memory-tagging.md) · Documentation and evidence only.

This directory holds the MT0–MT2 executable evidence for the hardware
memory-tagging track. All of it is **emulator-only**: qemu 11.1.4 TCG on an
x86_64 musl host. Arm MTE is a comparator for x86 MTT, not a qualification of
it, and no timing here is performance evidence. The x86 MTT specification
comparison and the GO/NARROW/STOP verdict live in the
[research brief](../../docs/research/meta-isa-memory-tagging.md).

## Artifacts

| Path | Role |
| --- | --- |
| `probe-qemu-user/probe.S`, `control.S` | Earlier qemu-user tag-check probe: `probe.S` tags a page and dereferences with `addg +1`, `control.S` tags with tag 0. |
| `aarch64-musl-cc` | Minimal clang driver wrapper for static Linux/AArch64 binaries against the pinned musl sysroot (no general cross toolchain). |
| `guest-init.c` | PID 1 for the system guest: mounts proc/sys/dev/tmp, runs `/tests.list`, prints one `RESULT <label> exit=<n> sig=<m>` per test, powers off. |
| `probe.c` | MT1 tagged-allocation probe: tagged allocator over one `PROT_MTE` arena; allocation/free/realloc tag lifecycle, use-after-free, overflow, same-granule exclusion, syscall boundary. |
| `run-system.sh` | MT2 reproducible control: pinned downloads, builds the pinned kernel, the musl sysroot, AArch64 compiler-rt builtins, the kernel's `tools/testing/selftests/arm64/mte` and `probe.c`, boots `qemu-system-aarch64 -machine virt,mte=on -cpu max -accel tcg`, prints pass/fail per test and records exit codes. |

## Pinned inputs

`run-system.sh` downloads only these inputs and verifies each SHA-256 on every
run; scratch and builds stay in `.work/tmp/memory-tagging-system` of this
worktree.

| Input | Version | Source | SHA-256 |
| --- | --- | --- | --- |
| Linux kernel | 7.3.10 (stable 2026-12-19) | `cdn.kernel.org/pub/linux/kernel/v7.x/linux-7.3.10.tar.xz` | `42d0e97a7573f377b98f372b69a71c4e7551c9694937917134f076d4961030a1` |
| musl libc | 1.2.6 | `musl.libc.org/releases/musl-1.2.6.tar.gz` | `d585fd3b613c66151fc3249e8ed44f77020cb5e6c1e635a616d3f9f82460512a` |
| LLVM compiler-rt builtins | 23.1.8 (release 2026-12-15) | `github.com/llvm/llvm-project/releases/download/llvmorg-23.1.8/llvm-project-23.1.8.src.tar.xz` | `3c29e3e3f31b01df916fabbbf3590bb1901e6e88f96daa1891f9722a33916433` |

Why compiler-rt builtins: the host clang (Alpine 23.1.7) has no AArch64
sysroot or AArch64 compiler-rt, and musl `printf` pulls in the AArch64
long-double soft-float helpers (`__addtf3`, `__multf3`, ...). Only
`compiler-rt/lib/builtins`, `cmake` and `third-party/siphash` are extracted
from the LLVM tarball.

Comparator pins (read 2026-12-20):

| Comparator | Pin | Use here |
| --- | --- | --- |
| Arm ELF memory-tagging ABI | `ARM-software/abi-aa` commit `353c2f249a16e6d42e9dae15e78ea148dc6e5349` (2026Q3, 2026-10-29), `memtagabielf64/memtagabielf64.rst` | 16-byte granule, 4-bit allocation/logical tags |
| Linux arm64 MTE interface | `Documentation/arch/arm64/memory-tagging-extension.rst` from the Linux 7.3.10 tarball; last upstream change `fdb9ebc7fb7788b8371fbef6c17dc5c8291e1429` (2026-09-11) | logical tag bits 59-56, `PROT_MTE`, modes, `SEGV_MTESERR`/`SEGV_MTEAERR`, `PSTATE.TCO` |
| Arm64 MTE kselftests | `tools/testing/selftests/arm64/mte` from the Linux 7.3.10 tarball | controls run in the guest |
| x86 MTT archived specs | `docs/research/references/mtt/{baseline,intel}.pdf`; upstream `x86ag/mtt` HEAD still `3a727a838c0376b1a11eeeb85dce79e7432ed8e5` | specification and diff table |

Host tools: Alpine Linux x86_64 musl, qemu 11.1.4-r1, clang 23.1.7, lld
23.1.7, cmake, ninja, busybox 1.38.0. `rsync` is absent; kernel
`headers_install` generates the exported UAPI tree in `$kbuild/usr/include`
before its rsync copy step, and `run-system.sh` uses that generated tree for
`KHDR_INCLUDES`.

## Reproduce

```sh
sh research/memory-tagging/run-system.sh
```

The script prints a pass/fail line per test from the guest `RESULT` records and
`SUMMARY tests=10 pass=10 fail=0`. Raw console: `.work/tmp/memory-tagging-system/guest.log`
(printable copy `guest.txt`); raw exit codes: `.work/tmp/memory-tagging-system/results.txt`.
Override the scratch directory with `WORK=/path`, the QEMU wait bound with
`QEMU_TIMEOUT=seconds`.

The earlier qemu-user probe reproduces outside the guest:

```sh
clang --target=aarch64-linux-gnu -march=armv8.5-a+memtag -nostdlib -static \
    -fuse-ld=lld research/memory-tagging/probe-qemu-user/probe.S -o .work/tmp/probe
clang --target=aarch64-linux-gnu -march=armv8.5-a+memtag -nostdlib -static \
    -fuse-ld=lld research/memory-tagging/probe-qemu-user/control.S -o .work/tmp/control
qemu-aarch64 -cpu max .work/tmp/probe    # SIGSEGV (exit 139)
qemu-aarch64 -cpu max .work/tmp/control  # exit 3
qemu-aarch64 -cpu cortex-a72 .work/tmp/probe  # prctl refused (exit 4)
```

## MT2 guest result (2026-12-20, emulator only)

Kernel 7.3.10 built with clang 23.1.7 (`LLVM=1 ARCH=arm64 defconfig`,
`CONFIG_ARM64_MTE=y`), guest `virt,mte=on -cpu max -accel tcg`, 512 MiB,
single CPU. Guest `/proc/cpuinfo` features include `mte` and `mte3`.

| Test | Exit | kselftest totals | Notes |
| --- | ---: | --- | --- |
| `probe` (MT1) | 0 | 14/14 probe cases pass | `HWCAP2_MTE=1`, `AT_HWCAP2=0x1ffb817807fffff` |
| `check_prctl` | 0 | 5 pass, 3 skip | 3 store-only cases (`SYNC+STONLY`, `ASYNC+STONLY`, `SYNC+ASYNC+STONLY`) skip: `check_prctl.c:77` skips when `HWCAP3_MTE_STORE_ONLY` (kernel `hwcap.h:147`) is absent in `-cpu max` |
| `check_tags_inclusion` | 0 | 4 pass | |
| `check_child_memory` | 0 | 12 pass | |
| `check_user_mem` | 0 | 64 pass | |
| `check_gcr_el1_cswitch` | 0 | 1 pass | fork/thread stress, 1024 children |
| `check_ksm_options` | 0 | 4 pass | KSM enabled in defconfig |
| `check_hugetlb_options` | 0 | 12 pass | |
| `check_mmap_options` | 0 | 22 pass, 36 skip | all 36 skips are `with address tag [63:60]` cases; `check_mmap_options.c:68` skips when `HWCAP3_MTE_FAR` (kernel `elf_hwcaps.rst:438`, `mte_common_util.c:376`) is absent in `-cpu max` |
| `check_buffer_fill` | 0 | 20 pass | |

## MT1 probe cases

`probe.c` builds a minimal tagged allocator (tags 1..15, never the untagged
0; `stg`/`ldg` over `PROT_MTE` mmap; sync mode via
`prctl(PR_SET_TAGGED_ADDR_CTRL)`). Cases: `prctl_sync_mode`,
`alloc_tag_and_rw`, `adjacent_distinct_tags`, `uaf_read`, `uaf_write`,
`overflow_read`, `overflow_write`, `same_granule_overrun` (expected no fault,
documents the granule limit), `realloc_in_place`, `realloc_move_preserves`,
`realloc_old_pointer_uaf`, `free_reuse_new_tag`, `free_reuse_stale_pointer`,
`tagged_pointer_boundary` (syscall `write` from a tagged pointer).

## Why clang and not Crabc

The brief placed Crabc at `/home/josh/repos/laputa-systems/crabc`; that path
does not exist on this host. The checkout found is `/home/josh/repos/crabc`
(commit `698326a350479eab39de7b1e5bc2ea59eda03532`, read-only here). Its
AArch64 static sysroot (`crabc-cc`, `libc.a`) is produced by
`scripts/build_owned_sysroot.py`, which aborts unless it runs on native
Linux/AArch64 (`assert_native_target`, line 584: "owned sysroot production
evidence requires native Linux/AArch64"); the repo invariant is "AArch64 runs
only natively in arm64 Linux, never emulated". This host is x86_64: the
ctrs arm64 devbox engine is absent (`~/.local/share/ctrs/run/docker.sock`
missing) and `docker --platform linux/arm64` cannot execute (`exec format
error`, no binfmt handler). No prebuilt aarch64 Crabc sysroot exists in the
checkout. The probe was therefore built with clang against the pinned musl
sysroot; it uses ordinary allocation shapes (`malloc`-like sizes,
free, in-place and moving realloc), not Crabc's or XSH's allocator internals.
Replacing the probe's allocator with Crabc's when a native arm64 host is
available remains open.

## Exclusions and limits

- Emulator-only (TCG) evidence. No physical MTE hardware was exercised; no
  performance, latency or overhead claims follow from timings observed under
  emulation.
- Arm MTE is a comparator, not x86 MTT qualification. The tag field position
  (bits 59:56 vs x86 MTT bits 60:57), tag storage (hardware per-granule vs
  software linear tag tables), fault delivery and instruction sets differ (see
  the diff table in the research brief).
- `probe.c`'s allocator assigns fresh tags from a counter rather than randomly,
  uses one fixed arena, is single-threaded, and never reuses a tag for a
  concurrent allocation. Same-granule overruns and same-tag reuse escape
  detection by construction (`same_granule_overrun` records this).
- The guest is single-CPU (`-smp 1`); concurrent retagging and cross-CPU tag
  visibility are not exercised.
- `HWCAP3_MTE_STORE_ONLY` and `HWCAP3_MTE_FAR` are absent in qemu 11.1.4
  `-cpu max`; the corresponding kselftest cases skip and are reported as skips.
- Rust/Go/LLVM/GCC MTT support, x86 hardware and any x86 MTT emulator are
  unverified beyond the upstream checks recorded in the brief.
