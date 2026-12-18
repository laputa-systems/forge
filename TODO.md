Prefix: FRG
Next: 7

### FRG-3 · P2 · Releases cannot compile for x86_64-unknown-none, so the Asterinas guest kernel has no released backend

- **Area:** target support, release contents
- **Where:** `crates/forge/src/lib.rs` target table; the freestanding work merged from `review/asterinas-freestanding-x86` (`b7efc558`); regression test `tests/run_x86_none.sh`
- **Problem:** `release-f69f189183dca49437143aad9144c8ffb0cbc62e` (x86_64 musl archive `05e4883e…`, backend `71afc2dd…`) rejects the Asterinas guest target: `rustc --target x86_64-unknown-none -Zcodegen-backend=…/librustc_codegen_forge.so` fails with "target `x86_64-unknown-none-elf` is not supported by Forge yet", with or without `FORGE_EXPERIMENTAL_X86_NONE` (neither the backend nor `bin/forge` contains that string; the earlier release backend `e8e4a2a0…` does not either). The Asterinas Forge PVH kernels qualified in November used an unreleased backend (`8c65638e…`) whose build is lost, so no released Forge can rebuild a Forge-codegen Asterinas kernel. Found by crabc's joint guest qualification (step 2, vary only the kernel), which needs a control and Forge-runtime kernel pair built with the same pinned backend as the XSH userspace.
- **Recommendation:** Deliver by a local build at a pinned commit, not a release (owner direction 2026-12-13: Forge is ours to fix, and consumers need only a plugin matching the guest's rustc). Landed on main: the freestanding x86 work, opt-in through `FORGE_EXPERIMENTAL_X86_NONE=1`, with `tests/run_x86_none.sh` driving the plugin through rustc. Acceptance: the plugin built from the merged main commit with rustc `nightly-2026-11-09` compiles the Asterinas PVH guest kernel through OSDK with no LLVM fallback, and two fresh builds are byte-identical. Close only when the crabc/Asterinas joint qualification records that result; a release that ships `x86_64-unknown-none` is a separate decision.
- **Fix with:** root-cause
- **Effort:** L

### FRG-6 · P3 · A damaged whole-program module stops the link instead of being rebuilt, and is unchecked on macOS and AArch64

- **Area:** whole-program LTO, incremental builds
- **Where:** `crates/rustc_codegen_forge/src/lto.rs` (`ModuleRecord`, `role`); `crates/rustc_codegen_forge/src/driver.rs` (`module_record_object`); regression tests `tests/run_forge_lto_sidecar.sh` and the `lto::a_damaged_library_module_fails_the_link_end_to_end` test
- **Problem:** The fix for the silent loss of whole-program LTO (a missing, cut-short or changed `.forge-lto` file of a library cargo considers fresh) refuses the link and names the crate and the file; it does not rebuild the library, so the user runs `cargo clean -p <package>`. Libraries built before the record existed carry none and stay unchecked until rebuilt. The tests ran on x86_64 Linux musl only; the Mach-O symbol spelling (leading underscore) and the deferred-library path on Darwin are pending the owner's macOS laptop.
- **Recommendation:** Let `forge` verify each library's module record before it hands a fresh build to cargo, and rebuild only the damaged crate. Run `tests/run_forge_lto_sidecar.sh` on macOS and AArch64.
- **Fix with:** root-cause
- **Effort:** M
