Prefix: FRG
Next: 5

### FRG-4 · P2 · aarch64 inline assembly with spaced local-label references fails under --no-llvm-fallback

- **Area:** inline assembly, aarch64-unknown-linux-musl
- **Where:** the inline-assembly path that hands `asm!` templates to the system GNU assembler
- **Problem:** With `release-f69f189183dca49437143aad9144c8ffb0cbc62e` on native aarch64 Linux, XSH `5cfbcda1` cannot build with `forge build --no-store --no-llvm-fallback`. The `graviola` crate writes numeric local-label references with a space before the direction (`cbnz x4, 2 b`). LLVM's assembler, which rustc's `asm!` contract follows, accepts that spelling; GNU `as` rejects it. With fallback allowed, Forge compiles every other unit and sends only `graviola` to LLVM, and that XSH passes crabc's AArch64 replay rows. One-file repro, which builds with LLVM and fails under `--no-llvm-fallback`: `pub fn count_down(mut x: u64) -> u64 { unsafe { core::arch::asm!("2:", "sub {0}, {0}, #1", "cbnz {0}, 2 b", inout(reg) x) }; x } fn main() { println!("{}", count_down(std::hint::black_box(5u64))); }`. Found by crabc's AArch64 static replay (2026-12-14).
- **Recommendation:** Accept the operand spellings LLVM's integrated assembler accepts for `asm!` templates, either by normalizing numeric local-label references before handing them to GNU `as` or by assembling through an assembler with LLVM's syntax. Acceptance: the repro and XSH `5cfbcda1` build on aarch64 with `--no-llvm-fallback` and run the repro to print `0`. Status 2026-12-15: the compiler fix from #14 is on main via [#16](https://github.com/laputa-systems/forge/pull/16) at `1380650f8a2e14c28e549ce592da67a6a63d4c90`. The exact native ARM GNU witness ran with Forge and LLVM, both printing `0`; the full Linux and Apple Silicon CI passed. The isolated source patch is [upstream #1375](https://github.com/0xtlt/forge/pull/1375). The exact sealed ARM XSH consumer replay, not the compiler patch, is the remaining gate. No release or consumer repin.
- **Status 2026-12-15 follow-up:** On native aarch64 Linux with GNU as 2.45.1, XSH `b8667321d`'s unchanged vendored graviola 0.4.5 built with `forge +nightly-2026-11-13 build --release --locked --no-store --no-llvm-fallback -p graviola` (exit 0). The expanded numeric-label regression passed with both GNU as and LLVM. The full sealed XSH consumer replay remains open.
- **Fix with:** root-cause
- **Effort:** M

### FRG-3 · P2 · Releases cannot compile for x86_64-unknown-none, so the Asterinas guest kernel has no released backend

- **Area:** target support, release contents
- **Where:** `crates/forge/src/lib.rs` target table; the freestanding work merged from `review/asterinas-freestanding-x86` (`b7efc558`); regression test `tests/run_x86_none.sh`
- **Problem:** `release-f69f189183dca49437143aad9144c8ffb0cbc62e` (x86_64 musl archive `05e4883e…`, backend `71afc2dd…`) rejects the Asterinas guest target: `rustc --target x86_64-unknown-none -Zcodegen-backend=…/librustc_codegen_forge.so` fails with "target `x86_64-unknown-none-elf` is not supported by Forge yet", with or without `FORGE_EXPERIMENTAL_X86_NONE` (neither the backend nor `bin/forge` contains that string; the earlier release backend `e8e4a2a0…` does not either). The Asterinas Forge PVH kernels qualified in November used an unreleased backend (`8c65638e…`) whose build is lost, so no released Forge can rebuild a Forge-codegen Asterinas kernel. Found by crabc's joint guest qualification (step 2, vary only the kernel), which needs a control and Forge-runtime kernel pair built with the same pinned backend as the XSH userspace.
- **Recommendation:** Deliver by a local build at a pinned commit, not a release (owner direction 2026-12-13: Forge is ours to fix, and consumers need only a plugin matching the guest's rustc). Landed on main: the freestanding x86 work, opt-in through `FORGE_EXPERIMENTAL_X86_NONE=1`, with `tests/run_x86_none.sh` driving the plugin through rustc. Acceptance: the plugin built from the merged main commit with rustc `nightly-2026-11-09` compiles the Asterinas PVH guest kernel through OSDK with no LLVM fallback, and two fresh builds are byte-identical. Close only when the crabc/Asterinas joint qualification records that result; a release that ships `x86_64-unknown-none` is a separate decision.
- **Fix with:** root-cause
- **Effort:** L

