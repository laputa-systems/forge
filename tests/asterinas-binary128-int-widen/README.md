# Pinned x86_64 bare-metal i64/u64 to f128

This is a freestanding diagnostic, not a sysroot or production conversion
approval. The independent oracle derives the IEEE binary128 fields directly
from integer bits, using unsigned subtraction for signed magnitude and
repeated shifts to find its highest set bit. No 64-bit integer needs rounding
in binary128's 113-bit significand. Both roots use RDI for input and return
the low/high words in RAX/RDX. The executable uses no host runtime.

Each root tests 102,048 deterministic raw inputs, checking both sides of each
power of two (including zero, signed minimum and unsigned maximum), plus
100,000 distributed patterns. A comparator using the opposite signedness must
fail, and LLD must refuse a link with no provider. The exact rebuilt November
9 OSDK LLVM archive is identified by SHA-256 in the runner; its public and
typed entry points came from CGUs 00/14 for `__floatditf` and 11/14 for
`__floatunditf`.

Run each reference with `sh run.sh ROOT llvm RLIB PINNED_RUST_LLD FRESH_OUT`.
If the linker is musl-dynamic and the host doesn't provide its interpreter,
point `RUST_LLD_LAUNCH` at a wrapper that invokes the same hashed linker
through that toolchain's musl loader.

For the typed/native runs, use `../asterinas-binary128-width/typed-inventory.sh`
with the exact capture, fresh absolute scratch directory, pinned Forge
backend and root. With no extra argument it emits receipts only. With
`--native`, it will only produce `forge-quad-width-probe.o` if the exact
reviewed typed graph and data digests match. It deliberately emits no rlib.
Link each output with `sh run.sh ROOT forge OBJECT PINNED_RUST_LLD FRESH_OUT`.
This fixture checks only the independently linked object; it does not put the
object into a sysroot or claim a guest boot.

Run `python3 audit-data.py ROOT RLIB OBJECT` to check the original and Forge
native relocation walks independently. The only data are the relocated
24-byte `Location` records in the pinned source file. Forge keeps one extra
identity-equal `conv.rs:55:9` record because two typed spans use different end
columns. Changing the column in the actual unsigned Forge object from
`33:9` to `33:10` makes the audit fail even though the vector output is not a
test of diagnostic provenance.

| Root | Typed nodes / calls / intrinsics / no-op drops | Exact Forge object SHA-256 | Sole-provider ELF SHA-256 |
| --- | --- | --- | --- |
| `__floatditf` | 25 / 25 / 1 / 1 | `a43af8b5728208534ea0575f7fbc8ca0964c0d51d4250b8288f880d8510aff96` | `c5a9ecaa8716802802ed013e2a09b3d7227561df294a916304e92f0048f0226c` |
| `__floatunditf` | 12 / 11 / 1 / 0 | `a09cb6d35ea62f627d01a0c0a493102ee496230b312a5b11753660d342b121ed` | `1ebfbbfb068522702e03c9a6f5d836f91bc272c125e76315b387ac9720c041c8` |

The signed wrapper passes the concrete Rust function item
`u64_to_f128_bits`. The accepted compiler-generated `Fn::call` shim
takes a reference to that function-item type and a `u64`, returns a
`u128`, and the MIR call inside it has a statically resolved `FnDef`.
The pinned signed caller's drop of that same nonprojected item resolves
to rustc's no-op drop glue. Neither function-pointer receivers nor actual
drop glue are admitted. There are no upstream trap edges in either root.
Native relocation walks found 26 LLVM / 27 Forge sections (5 / 6 data)
for signed, and 14 / 15 (3 / 4 data) for unsigned.
