# Nov 9 binary128 add reference

This source-only replay is an LLVM-oracle fixture, not a Forge archive or a fallback.
Copy the fixture to a fresh scratch directory. Generate vectors there with
`python3 generate.py`; this independent oracle generator is not a build or
runtime dependency. In the same directory on the pinned Alpine/musl host,
provide absolute paths to the captured compiler-builtins archive, rustc,
and rust-lld:

    ARCHIVE=/absolute/compiler-builtins.rlib RUSTC=/absolute/rustc RUST_LLD=/absolute/rust-lld sh run.sh

Both pin checks are mandatory. Run without replacing the archive or adding another
provider. No archive, generated vectors, object or executable is included here.

The integer model decodes each finite operand as an exact signed multiple of 2^-16494
and rounds once when packing binary128. It tests 108,143 pairs, including every finite
exponent for cancellation, both parities at ties across eligible exponents, signed
zero, subnormals, finite/overflow boundaries, infinities, and NaN payload/sign. It is
not exhaustive over all binary128 pairs, rounding modes or FP status flags.

The primary executable calls the actual C __addtf3 symbol through the verified
four-GPR two-limb argument layout and RAX/RDX return layout. Exact link trace/map and
linked machine code assert .11 public C wrapper → .03 mangled C wrapper → .03 private
Rust add::<f128> → .04 Rust Float::normalize call sites. Link without the provider
must report undefined __addtf3 and produce no ELF.

The separate wrapped binary inserts only a counter before tail-jumping to the
original .04 normalize, with no argument or result mutation. It verifies two hits
for minsub + 2*minsub then repeats the corpus. The primary arithmetic result is
always uninstrumented. It does not qualify any future Forge provider, ABI or archive.

## Independent emitted-object gate

The scratch-only `audit.py` admits a list of **native x86-64 relocatable
objects**, not an archive, and inventories their exact bytes, allocated
sections, definitions, undefined symbols (including weak externals), and every
allocated-section relocation. Relocation rows record source section and
offset, type, signed addend, destination symbol metadata, and destination
section index/name or undefined status. Section indexes preserve ownership
when the relocation targets an unnamed local section symbol. The inventory
also captures the allocated data bytes by digest.

After the candidate Forge emission exists, capture an inventory and review it
independently against the pinned compiler/source/options, typed MIR/FnAbi
identities, raw disassembly, and reference oracle. **Do not auto-approve a
candidate by generating and accepting its own manifest in a single run.**
A digest identifies the bytes, not which compiler created them.

```sh
python3 audit.py --provider quad-root.o start.o vdata.o driver.o quad-root.o quad-body.o > observed.json
# After independent review, use the exact reviewed inventory:
python3 audit.py --provider quad-root.o --expected reviewed.json \
    --rust-lld /absolute/pinned/rust-lld --output forge-quad.elf \
    start.o vdata.o driver.o quad-root.o quad-body.o > verified.json
timeout 12s ./forge-quad.elf
```

The examples assume that the two candidate objects cover the actual complete
closure; pass additional separately audited object files if needed. Compile
the reference fixture's `start.S`, `vdata.S` and uninstrumented driver exactly
as in `run.sh`, with the pin-checked vector corpus. The proof link snapshots
the reviewed object bytes, explicitly uses only those objects with the Nov 9
musl rust-lld by digest, checks the selected root in the linker trace, and
refuses an executable with dynamic segments or unresolved symbols. It
publishes the test ELF without clobbering an existing path and records the
image digest. Supply `--musl-loader /absolute/loader /absolute/libdir` only
when running the pinned linker on a test host without the native interpreter
installed. This is a scratch proof, not a change to the guest link or archive
writer.

A competing public provider is rejected even if it is weak or hidden in an
archive that the linker would not extract. Unresolved external symbols,
relocation-recognized code cycles, and changes to recorded code or data
ownership also fail closed. The verifier does not recover indirect control
flow or intra-section branches without relocations; disassembly and typed-IR
review still have to establish the complete call and data closure. It does not
admit unreviewed candidate archives. An archive/final-guest test must audit the
actual inputs and link map separately.

`RUST_LLD=/absolute/pinned/rust-lld sh audit-test.sh` runs a synthetic native
positive and missing-provider, unresolved-helper, competing weak object,
discarded weak archive, cyclic call, altered data, and no-clobber controls.
Optional `LLVM_ARCHIVE` runs the competing-provider negative using the exact
pinned LLVM .11 member; optional `MUSL_LOADER` and `MUSL_LIBDIR` run the pinned
linker via an explicit loader. Neither the synthetic fixture nor the LLVM
oracle is a Forge-emitted quad-add qualification.

### Post-link direct-control-flow discriminator

After the input gate, use `audit-linked.py` to follow direct calls and tail
jumps starting at `__addtf3` in the **unwrapped** static ELF. It prints the
reached named bodies and their hashes, transfer offsets, local branch
targets, and observed RIP-relative data owners. Intra-function control
transfers must land on decoded instruction boundaries; recursion, indirect
transfers, unknown executable targets, and ambiguous function addresses are
rejected. This pass checks actual linked instructions even when the assembler
resolved calls within one section without leaving a relocation.

Inspect its report independently and use `--expected reviewed-linked.json`
to compare a replay. Pin the precise required unwrapped edge with
`--require-edge CALLER_SYMBOL NORMALIZE_SYMBOL COUNT` (arguments are the
caller symbol, destination symbol, and positive static edge count). Do not
assume a Forge build must match LLVM code addresses or retain the same
number of instructions. Use the pinned LLVM path for comparison, not as a
substitutable provider. `run.sh` checks the LLVM reference's known direct
chain and rejects the separately instrumented link as an unwrapped witness,
even though both binaries pass the arithmetic corpus.

The linked inventory distinguishes data-looking immediates from proven
references: x86-64 immediates can be integers coincidentally in a mapped
range. Use the exact pre-link object/data relocation audit for their actual
ownership, and use the explicit linker trace/input record to disprove a
competing provider. A final ELF alone cannot show which archives the linker
ignored. This is a narrow Freestanding x86-64 check using GNU `objdump`, not
a general disassembler, indirect-call proof or guest qualification. The
`audit-linked-test.sh` controls include a same-section Normalize call with
no ELF relocation, a successful-but-bypassed Normalize, recursion, indirect
calls, and a RIP-relative reference outside data.
