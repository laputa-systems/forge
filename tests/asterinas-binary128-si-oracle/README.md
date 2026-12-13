# Pinned 32-bit integers ↔ binary128

One scratch probe replays four actual compiler-builtins C functions:
`__fixtfsi(f128) -> i32`, `__fixunstfsi(f128) -> u32`,
`__floatsitf(i32) -> f128`, and `__floatunsitf(u32) -> f128`.
The cohort checks the direction and signedness of each direct C ABI slot.
A scalar quad uses the pinned pair of machine-word registers; a 32-bit
integer is a direct word, not a quad or an indirect aggregate.

The independent freestanding C oracle encodes 65,731 raw integer inputs
exactly and decodes 524,534 raw quad inputs using its 113-bit significand.
Widening is exact, including i32::MIN and u32::MAX. Narrowing truncates
toward zero, saturates to signed/unsigned limits or zero as appropriate,
and returns zero for signed/unsigned NaN inputs. The vectors cover both
zero signs, each exponent boundary, one-hot NaN payloads for both signs,
and exact integer ±1 around the signed and unsigned upper limits.
A control expects unsigned maximum for a signaling NaN instead of zero
and must fail on that exact root.

Run inside the pinned Alpine scratch using fresh absolute output paths:

```sh
export RUST_LLD=/work/tc09/lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld
sh tests/asterinas-binary128-si-oracle/run.sh reference "$PINNED_LLVM_RLIB" "$REF_OUT"
bash tests/asterinas-binary128-si-oracle/emit-si.sh "$CAPTURE" "$OBJECT_OUT" "$FORGE_BACKEND"
sh tests/asterinas-binary128-si-oracle/run.sh candidate "$OBJECT_OUT/forge-quad-si-probe.o" "$NATIVE_OUT"
```

The sources, original OSDK argv, compiler revision, linker, and reference
archive are pinned. Each root fails to link without its provider. LLVM
and Forge are separate static links, never mixed. No build-std archive,
guest, release, platform access, or new default is qualified.

One acyclic manifest covers 66 typed instances, 89 direct MIR call sites,
3 integer CLZ sites, 5 no-op drops (one concrete FnDef, four closure
locals), and 2 exact upstream integer-log terminal traps. No actual
indirect calls are admitted. The shared width-probe checker accepts only
the pinned zero-sized `u32_to_f128_bits` FnDef behind `Fn::call`.
The separate LLVM link retains 60 bodies: 53 exact spellings, four
private C wrappers, three private Float trait aliases. Six remaining
typed core leaves are not separate LLVM native bodies.

The independent linked LLVM caller-location inventory contains ten
records for `conv.rs` (`33:9`, `76:24`, `76:48`, `368:42`, `400:23`,
`405:42`, `409:30`, `412:33`, `412:48`, `414:24`) and
`int_traits.rs:301:1`. The Forge gate pins both source paths and exactly
reconciles retained duplicates and the `403:13` location in the wider
generic branch that cannot execute for 32-bit destinations.

The isolated native object has 60 defined functions, four hidden C
exports, 79 E8/PLT32 direct calls across 73 typed pairs, 24 PC32
code-to-location references, and 24 readonly relocations to the two
local source paths; its 60 unwind references target local text only.
In both narrowing functions the cold `403:13` references lie behind
a branch that always skips the wider arm (literal 32 compared with
128). A separate scratch source mutation replacing the concrete FnDef
with `as fn(u32) -> u128` is refused at the actual `Fn::call` site.
Both separate static providers pass all 1,180,530 results and reject
the deliberately incorrect signaling-NaN expectation.
