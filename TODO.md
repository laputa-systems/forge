Prefix: FRG
Next: 6

### FRG-5 · P1 · The x86-64 XSH dist build still sends the target proc_macro library to LLVM

- **Area:** Forge target selection and x86 code generation
- **Where:** crates/forge-tool/src/wrapper.rs, Invocation::uses_forge and Invocation::refused
- **Problem:** At XSH b5b27a540489471bbfbf1eec89837105cb11a3a6 with the locked Forge release-f69f189183dca49437143aad9144c8ffb0cbc62e, run XSH_CODEGEN=forge FORGE_NO_LLVM_FALLBACK=1 cargo dev dist on native Linux x86-64 with XSH_DOCKER_FORGE pointing to that installation. The target rust-src proc_macro/src/lib.rs invocation has --target x86_64-unknown-linux-musl --crate-type lib --emit=dep-info,metadata,link and __FORGE_NO_LLVM_FALLBACK=1, but no Forge plugin. The documented build-std exception remains at Forge 499535c2. The release smoke passes. The copied-product check fails on the disabled distribution xshi. Earlier copied-product reports substituted a shell script and are invalid.
- **Recommendation:** Qualify the real target proc_macro crate on Forge, including the f16 API that motivated the exception. Preserve host proc-macro behavior. Test target selection and prove the exact native Linux dist build has no target LLVM units before promoting a compiler.
- **Fix with:** root-cause
- **Effort:** M

### FRG-3 · P2 · Releases cannot compile for x86_64-unknown-none, so the Asterinas guest kernel has no released backend

- **Area:** target support, release contents
- **Where:** `crates/forge/src/lib.rs` target table; the freestanding work merged from `review/asterinas-freestanding-x86` (`b7efc558`); regression test `tests/run_x86_none.sh`
- **Problem:** `release-f69f189183dca49437143aad9144c8ffb0cbc62e` (x86_64 musl archive `05e4883e…`, backend `71afc2dd…`) rejects the Asterinas guest target: `rustc --target x86_64-unknown-none -Zcodegen-backend=…/librustc_codegen_forge.so` fails with "target `x86_64-unknown-none-elf` is not supported by Forge yet", with or without `FORGE_EXPERIMENTAL_X86_NONE` (neither the backend nor `bin/forge` contains that string; the earlier release backend `e8e4a2a0…` does not either). The Asterinas Forge PVH kernels qualified in November used an unreleased backend (`8c65638e…`) whose build is lost, so no released Forge can rebuild a Forge-codegen Asterinas kernel. Found by crabc's joint guest qualification (step 2, vary only the kernel), which needs a control and Forge-runtime kernel pair built with the same pinned backend as the XSH userspace.
- **Recommendation:** Deliver by a local build at a pinned commit, not a release (owner direction 2026-12-13: Forge is ours to fix, and consumers need only a plugin matching the guest's rustc). Landed on main: the freestanding x86 work, opt-in through `FORGE_EXPERIMENTAL_X86_NONE=1`, with `tests/run_x86_none.sh` driving the plugin through rustc. Acceptance: the plugin built from the merged main commit with rustc `nightly-2026-11-09` compiles the Asterinas PVH guest kernel through OSDK with no LLVM fallback, and two fresh builds are byte-identical. Close only when the crabc/Asterinas joint qualification records that result; a release that ships `x86_64-unknown-none` is a separate decision.
- **Fix with:** root-cause
- **Effort:** L

