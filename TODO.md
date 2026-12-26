Prefix: FRG
Next: 10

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
- **Recommendation:** First make the optimizer say why it kept a load: with a debug variable set, one JSON line per load that forwarding looked at and kept, with the function, the load and the reason (a store on only one path, several stores that cover it together, a possible alias, a call in between), and one line per function with its spills and reloads. Off, it must not change the output or cost measurable time. Rank the reasons by the cycles of the functions in the three regions, and let that ranking choose the work. The candidates so far: store-to-load forwarding across joins and for a load covered by several earlier stores, then spills. Reproduce with `research/meta-isa/harness.sh build-crabc` and `run xsh-crabc 15` on branch `research/meta-isa`. Accept on that suite and `xsht check`, with the held-out suite and text size not worse.
- **Fix with:** make-it-fast
- **Effort:** L

### FRG-9 · P2 · An edit that moves lines costs Forge five times the extra CPU it costs LLVM

- **Area:** incremental builds, `dev` profile
- **Where:** what decides that a codegen unit changed, in `crates/rustc_codegen_forge`; start with positions in panic locations. The cause isn't established.
- **Problem:** In XSH (`-p xsh -p xsht`, opt level 0, no debug information) a changed constant in `src/runtime/eval/lower.rs` costs 25.0 s of CPU with Forge 0.2.4 and 18.1 s with LLVM. Adding or deleting a line at the same place costs 64.5 to 65.5 s with Forge and 25.9 s with LLVM (medians of 4 interleaved runs, spread under 7%). Wall time is equal on an idle 32-thread host, but with four worktrees building at once Forge needs 43.9 s and LLVM 31.9 s. Most real edits move lines. 0.2.3 behaves the same, and `FORGE_STORE_INCREMENTAL=0` doesn't help. See [benchmarks](docs/benchmarks.md#edits-in-a-warm-checkout).
- **Recommendation:** Compare the units rustc reuses with each backend for the two edits (`-Zincremental-info`), then where the time goes in the units that Forge compiles again. The function cache (`FORGE_CGU_CACHE`) works only from O1 up.
- **Acceptance:** Adding a line costs at most 1.5 times LLVM's CPU on the same edit, with identical output from a clean build.
- **Fix with:** make-it-fast
- **Effort:** M

### FRG-6 · P3 · A damaged whole-program module stops the link instead of being rebuilt, and is unchecked on macOS and AArch64

- **Area:** whole-program LTO, incremental builds
- **Where:** `crates/rustc_codegen_forge/src/lto.rs` (`ModuleRecord`, `role`); `crates/rustc_codegen_forge/src/driver.rs` (`module_record_object`); regression tests `tests/run_forge_lto_sidecar.sh` and the `lto::a_damaged_library_module_fails_the_link_end_to_end` test
- **Problem:** The fix for the silent loss of whole-program LTO (a missing, cut-short or changed `.forge-lto` file of a library cargo considers fresh) refuses the link and names the crate and the file; it does not rebuild the library, so the user runs `cargo clean -p <package>`. Libraries built before the record existed carry none and stay unchecked until rebuilt. The tests ran on x86_64 Linux musl only; the Mach-O symbol spelling (leading underscore) and the deferred-library path on Darwin are pending the owner's macOS laptop.
- **Recommendation:** Let `forge` verify each library's module record before it hands a fresh build to cargo, and rebuild only the damaged crate. Run `tests/run_forge_lto_sidecar.sh` on macOS and AArch64.
- **Fix with:** root-cause
- **Effort:** M
