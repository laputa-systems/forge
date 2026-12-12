# Scratch binary128 wire audit (not sysroot support)

On x86-64 Linux with the pinned Nov 9 rustc, its installed freestanding target,
its rust-lld, and GNU-compatible cc, nm, objdump and readelf:

    RUSTC=/absolute/rustc RUST_LLD=/absolute/rust-lld sh tests/asterinas-binary128-wire/run.sh /absolute/forge-backend.so

The runner checks the pinned compiler hash and prints the backend and ELF hashes.
It first links the same fixture with two pinned LLVM objects as a control. It
then replaces one object with the isolated Forge candidate, exercising external
C ABI forwards in both directions. For nine raw payloads (including signed
zeros, subnormals, infinities and signaling/quiet NaNs), it checks identity,
R9-to-stack split placement and the odd already-spilled stack case. A trailing
u64 is checked independently at both pressure boundaries. The C-side assembly
thunks explicitly translate generic i128 caller layout to the pinned binary128
wire layout; generic i128 is not the oracle. The linked executable has no
archives, helper routines, dynamic loader, or SIMD instructions.

The diagnostic-only receipts must refuse publication. Separate actual opt-in
negative cases check casts, arithmetic, vectors, sret, indirect calls, Rust ABI
quad definitions and callees, C-unwind, and pure integer inputs. An unset or zero transport flag must retain the old f128
refusal; the unchanged default integer object must be byte-identical.
This does not qualify general Rust ABI surfaces, arithmetic, memory ordering,
compiler-builtins, sysroot, release, or kernel boot. Neither flag is a default.
