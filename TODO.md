Prefix: FRG
Next: 11

### FRG-3 · P2 · Releases cannot compile for x86_64-unknown-none, so the Asterinas guest kernel has no released backend

- **Area:** target support, release contents
- **Where:** `crates/forge/src/lib.rs` target table; the freestanding work merged from `review/asterinas-freestanding-x86` (`b7efc558`); regression test `tests/run_x86_none.sh`
- **Problem:** `release-f69f189183dca49437143aad9144c8ffb0cbc62e` (x86_64 musl archive `05e4883e…`, backend `71afc2dd…`) rejects the Asterinas guest target: `rustc --target x86_64-unknown-none -Zcodegen-backend=…/librustc_codegen_forge.so` fails with "target `x86_64-unknown-none-elf` is not supported by Forge yet", with or without `FORGE_EXPERIMENTAL_X86_NONE` (neither the backend nor `bin/forge` contains that string; the earlier release backend `e8e4a2a0…` does not either). The Asterinas Forge PVH kernels qualified in November used an unreleased backend (`8c65638e…`) whose build is lost, so no released Forge can rebuild a Forge-codegen Asterinas kernel. Found by crabc's joint guest qualification (step 2, vary only the kernel), which needs a control and Forge-runtime kernel pair built with the same pinned backend as the XSH userspace.
- **Recommendation:** Deliver by a local build at a pinned commit, not a release (owner direction 2026-12-13: Forge is ours to fix, and consumers need only a plugin matching the guest's rustc). Landed on main: the freestanding x86 work, opt-in through `FORGE_EXPERIMENTAL_X86_NONE=1`, with `tests/run_x86_none.sh` driving the plugin through rustc. Acceptance: the plugin built from the merged main commit with rustc `nightly-2026-11-09` compiles the Asterinas PVH guest kernel through OSDK with no LLVM fallback, and two fresh builds are byte-identical. Close only when the crabc/Asterinas joint qualification records that result; a release that ships `x86_64-unknown-none` is a separate decision.
- **Fix with:** root-cause
- **Effort:** L

### FRG-8 · P2 · XSH with Crabc's memory functions runs 10% slower under Forge than under LLVM

- **Area:** x86-64 optimizer, load forwarding and register allocation
- **Where:** `crates/forge-opt` (`cse`, `memcpyopt`), x86 register allocation; evidence in [`r0-census.md`](https://github.com/laputa-systems/forge/blob/58cdc8560dbf391b5b051824e6669ea7585f270f/docs/research/meta-isa/r0-census.md)
- **Problem:** On Zen 5, the XSH development suite costs 1.10 times LLVM's cycles when both builds use Crabc's `memcpy`, `memmove`, `memset` and `memcmp` (1.00 with stock musl, whose slow `memcpy` hides the gap). Three regions hold most of it: startup and frontend (1.10, 17.0% of Forge's cycles, cause not isolated), indexed row decode `ExprView::decode*` (1.13, 7.2%: reloads of fields just stored and in both arms of a branch, spills), and `indexed_eager_atom_value` (1.66, 5.4%: a wide load of a struct just written in pieces, which Forge does twice and LLVM once). Forge's XSH has 1.26 times LLVM's static stack loads and 1.56 times its stack stores. Matching LLVM in every region would cut 8.0% of Forge's cycles. The region rows are sampling profiles without confidence intervals, and inlining moves cycles between named functions; the whole-process `xsht check` ratio, 1.12 [1.10, 1.13], is a paired measurement. After the merge of upstream `f1f01fa1` (2026-12-24, 15 pairs, busy host) Forge runs 1.21 times LLVM's instructions on the same suite, where it ran 1.26 times before; the cycle ratio is about 1.09, with wide intervals (`json_lines_batch` 0.99, `fmt_batch` 1.25). The merge helped a little, and the gap is still open.
- **Recommendation:** The first step is done: `FORGE_KEPT_LOADS=<dir>` reports why each load stays and every function's spills and reloads (see "Why a load stays" in `docs/engineering-notes.md`), and [`frg8-kept-loads.md`](docs/research/frg8-kept-loads.md) ranks XSH's loads with it, weighted by executed data reads (callgrind), not by cycles. Of the 927,734 loads in `xsh`, first accesses are 61%, then `call` 9.0%, `one_path` 8.9%, `alias` 7.3%, `own_loop` 4.5%. In `ExprView::decode*`, after first accesses (62% of the reads) come `one_path` 12.7%, `late` 12.2% and `same_value_above` 7.1%; in startup and frontend `one_path` 6.2%, `own_loop` 5.8% and `meets_above` 3.9%; in `indexed_eager_atom_value` `call` 29.9%, a clone that fills the slot. Next, do the one change this supports: run `cse` once more at the end of the late pipeline at O2 and O3, after the last `cfg_simplify`. It removes 8,718 loads in `xsh` (342 in `ExprView::decode*` and 611 in the rest of the indexed decoder, 12% and 14% of their reads) and 10,930 in `xsht`; it removes none in `indexed_eager_atom_value`. After it, forwarding one value through joins whose paths write elsewhere (`same_value_above`), then a load on the path that lacks the value (`one_path`). Spills are few in the decoder (626 in 93 functions). Reproduce the cycles with `research/meta-isa/harness.sh build-crabc` and `run xsh-crabc 15` on branch `research/meta-isa`. Accept on that suite and `xsht check`, with the held-out suite, text size and compile time not worse.
- **Fix with:** make-it-fast
- **Effort:** L

### FRG-6 · P3 · The repair of a damaged whole-program module is unchecked on macOS and AArch64

- **Area:** whole-program LTO, incremental builds
- **Where:** `crates/forge-tool/src/lto_modules.rs`; `crates/forge-ir/src/module_record.rs`; `crates/rustc_codegen_forge/src/lto.rs` (`role`); `crates/rustc_codegen_forge/src/driver.rs` (`module_record_object`); regression tests `tests/run_forge_lto_sidecar.sh` and the `lto::a_damaged_library_module_fails_the_link_end_to_end` test
- **Problem:** `forge` finds a missing, cut-short or changed `.forge-lto` file before it starts cargo and has cargo compile that library and its dependents again, and the plugin still refuses the link when a module is damaged after that check. Libraries built before the record existed carry none and stay unchecked until rebuilt. The tests ran on x86_64 Linux only; the Mach-O symbol spelling (leading underscore) and the deferred-library path on Darwin are pending the owner's macOS laptop.
- **Recommendation:** Run `tests/run_forge_lto_sidecar.sh` on macOS and AArch64.
- **Fix with:** root-cause
- **Effort:** S

### FRG-10 · P4 · AArch64 code that loads or stores one lane of several vectors does not build

- **Area:** AArch64 vector intrinsics
- **Where:** `crates/rustc_codegen_forge/src/simd.rs` (`try_native_ldst`); `crates/forge-ir/src/a64_intrinsic.rs`; group 1 of [`aarch64-refused-intrinsics.md`](docs/research/aarch64-refused-intrinsics.md)
- **Problem:** 230 functions stop a build with "is not supported by rustc_codegen_forge yet": `vld2/3/4_lane`, `vst2/3/4_lane` and `vld2/3/4_dup` with their `q` forms, for every lane type but half floats. The whole-vector forms work. No published crate in the search named in that file needs one today, but code for pixels and other interleaved data uses them.
- **Recommendation:** Extend `try_native_ldst` with the single-structure forms of `ld2`/`ld3`/`ld4`/`st2`/`st3`/`st4` and with `ld2r`/`ld3r`/`ld4r` when a crate needs them. Compare each with LLVM bit for bit, the bytes around the stored ones included.
- **Fix with:** none
- **Effort:** M
