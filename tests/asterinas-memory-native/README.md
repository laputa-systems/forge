# Asterinas pinned memory providers

The mixed Forge-kernel witness ELF SHA-256
`34e18c3d7cfb741b112c8db8bbc8544bba05c016d8a1de90ab2d0e5167bda963`
retained five stock-runtime memory roots (`memcpy`, `memmove`, `memset`,
`memcmp`, `strlen`) and one out-of-line
`compiler_builtins::mem::impls::compare_bytes::{closure#3}`
(`memcmp` call from `ffffffff88cc7ba9` to `ffffffff88cc7c10`). This
opt-in test compiles the pinned Rust source of those providers with Forge
and exercises it without linking the stock runtime.

Use the Nov 9 pinned x86-64 musl rustc, plugin from integration tree
`05ec16162d817de284a465848df17ea3f3f37f5e` and the exact guest `core`
metadata from the captured OSDK build-std invocation:

```sh
tests/asterinas-memory-native/replay.sh /absolute/rustc /absolute/librustc_codegen_forge.so /absolute/libcore.rmeta /absolute/private/output
```

The replay checks all pins (including the three original Rust sources) and
uses GNU binutils, a GNU-compatible C compiler and Python 3 for its
disassembly audit. The C witness links with assembly for process startup
and direct syscalls for guard pages and exit. No host libc, LLVM Rust
runtime objects, or target runtime shim is linked in the Forge candidate.
A separate invocation of the same provider sources with LLVM is a control.
Both links must have all five roots and the real compare closure, 52
reachable bodies on the tested build, no recursive or indirect call route,
no undefined symbols, no ELF interpreter or dynamic dependencies. The
negative control links without either runtime object and must fail on all
five providers.

The historical build-std capture used `x86_64-unknown-none`, `+ermsb`,
`arch`, `mem`, `unmangled-names`, `mem_unaligned`, default
optimization level 0, static relocation and no red zone. The slice retains
those choices and real `#[mem_builtin]` macro expansion. It uses one CGU,
no debuginfo, default target panic-abort explicitly, and does not request
force-unwind tables. The rest of the compiler-builtins crate is not
included and its other feature flags do not select the pinned memory
source. The LLVM runtime in the mixed ELF was the stock prebuilt library;
its original build flags were not captured. This is a correctness proof
for the selected source only, not whole-archive or boot qualification.

Both candidate and control passed the whole witness on Linux x86-64:
all lengths 0–128 and all pairs of offsets 0–31 for copies and compares;
both overlapping directions, identity and separate ranges for memmove;
all positions and signs for a first unequal byte; destination return
pointers, canaries, direction flag and integer low-byte conversion; and
guard pages for zero-byte operations and lengths 1–256. String lengths
cross byte and word boundaries, including a terminator at the last byte
before an unmapped page. The witness is bounded and needs neither QEMU
nor KVM.
