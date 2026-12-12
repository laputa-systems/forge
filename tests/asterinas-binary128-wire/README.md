# Scratch binary128 wire audit (not sysroot support)

On x86-64 Linux with the pinned Nov 9 rustc, its installed freestanding target,
its rust-lld, and GNU-compatible cc, nm, objdump and readelf:

    RUSTC=/absolute/rustc RUST_LLD=/absolute/rust-lld sh tests/asterinas-binary128-wire/run.sh /absolute/forge-backend.so

The runner checks the pinned compiler hash and prints the backend and ELF hashes.
It first links the same fixture with two pinned LLVM objects as a control. It
then replaces one object with the isolated Forge candidate, exercising external
C and direct Rust ABI forwards in both directions, compiling each variant with panic=abort. For nine raw payloads (including signed
zeros, subnormals, infinities and signaling/quiet NaNs), it checks identity,
R9-to-stack split placement and the odd already-spilled stack case. A trailing
u64 is checked independently at both pressure boundaries. Two extra non-tail
forwarding shapes receive the quad in the first two GP registers and then
build new split/odd-stack outgoing layouts before consuming the call result. The C-side assembly
thunks explicitly translate generic i128 caller layout to the pinned binary128
wire layout; generic i128 is not the oracle. The linked executable has no
archives, helper routines, dynamic loader, or SIMD instructions.

The diagnostic-only receipts must refuse publication. Separate actual opt-in
negative cases check casts, arithmetic, vectors, sret, indirect calls, Rust ABI
aggregate/complex results, C-unwind, Rust with panic=unwind, and pure integer inputs. An unset or zero transport flag must retain the old f128
refusal; the unchanged default integer object must be byte-identical.
This does not qualify aggregate or general Rust ABI surfaces, arithmetic, memory ordering,
compiler-builtins, sysroot, release, or kernel boot. Neither flag is a default.

## Bitcast provenance, not admitted

With the pinned Rust compiler, run these from this fixture directory:

    "$RUSTC" --crate-type=lib --edition=2024 --target=x86_64-unknown-none -Cpanic=abort -Copt-level=0 --emit=mir -o /tmp/quad-bits-O0.mir bit-provenance.rs
    "$RUSTC" --crate-type=lib --edition=2024 --target=x86_64-unknown-none -Cpanic=abort -Copt-level=2 -Zmir-include-spans=yes -Zverbose-internals=yes --emit=mir -o /tmp/quad-bits-O2.mir bit-provenance.rs

The two named methods remain calls at O0. At O2, each is a typed Transmute
indistinguishable by operator and types from the corresponding explicit
transmute. The named inlined source scope is visible. A future slice must
authenticate the resolved core primitive DefId in the direct call or the
specific cast statement's inlined source ancestry, check exact input/output
types, and fail closed on missing or ambiguous provenance. Seeing an inlined
scope somewhere in the function is not sufficient. FloatToInt remains
numeric and is not part of the transport contract. No bitcast codegen is
enabled by this branch.
