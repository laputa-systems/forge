# Experimental x86-64 freestanding backend

This is an opt-in codegen experiment for Asterinas, not support for building or
booting a full kernel yet. It accepts the Rust target spelling
`x86_64-unknown-none` and the compiler's internal ELF spelling
`x86_64-unknown-none-elf`, not arbitrary targets with no operating system.

Use the matching fleet rustc (`nightly-2026-11-09`) and a plugin built for
that rustc. Select the plugin via `-Zcodegen-backend=/absolute/path/to/backend.so`
with `FORGE_EXPERIMENTAL_X86_NONE=1`. The first integration uses direct rustc
selection, not the Cargo wrapper. Static relocations are required. The scalar
lane bypasses Forge's optimizing pipeline and rejects hosted TLS, hosted
allocator hooks, PGO, deferred native code, floating-point and vector ABI
inputs. Inline copies, fills and stack-to-stack moves use integer registers;
overlap-safe moves call the freestanding memmove symbol. It uses the existing
frame emitter, which moves rsp before using stack slots. Handwritten assembly
uses the pinned rustc integrated assembler by default, not LLVM Rust codegen.
An explicit target C compiler can override it.

Regression witnesses: `cargo test -p forge --test targets` with and without
`FORGE_EXPERIMENTAL_X86_NONE=1`, and the paired [Asterinas PVH witness](
https://github.com/laputa-systems/asterinas/blob/review/forge-pvh-preflight/test/qualification/forge-pvh-probe.sh).
The latter checks the actual Xen note and linker script plus native execution
of a small atomic/assembly function. It does not establish kernel boot,
all ABI cases, or compatibility of a release image.
