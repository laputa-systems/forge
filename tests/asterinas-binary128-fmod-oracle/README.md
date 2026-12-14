# Original binary128 remainder: reference, ownership, and tracked Mul

This first checkpoint does not itself qualify native `fmodf128` or
the compiler-builtins archive. Keep normal admission and the
LLVM default unchanged.

On pinned Alpine x86-64, run `run-reference.sh` with the Nov 9 LLVM
compiler-builtins reference archive, its `rust-lld`, and a new output
directory. It calls the true weak `fmodf128` and reaches the original
generic body in the reference archive. The independent finite oracle
streams the exact significand bits and trailing zero bits through
integer long division. It does not share libm's short widening divide
or long reduction. It checks signed zero and exact result bits,
including subnormals; invalid operands must produce a quiet NaN.
The receipt includes a raw result digest, including NaN payloads, for
the separate, future candidate comparison. The 82,556 cases include
449 invalid pairs, all normal exponents with both signs, 4,327 nonzero
subnormal remainders in the reduction path and 7,979 long exponent
gaps. Wrong zero sign, swapped limbs and a missing provider are
refused; the reference is not linked into a future Forge candidate.

Replay `../asterinas-binary128-add-oracle/audit-original-cgu-div-ir.sh`
in mode `fmod-owners` against the pinned OSDK capture. The graph has 122
typed instances, 228 direct edges, one f128 binary operator, and 162
owner rows, including eight boundaries without an original CGU
definition. The exact .05 `fmod::<f128>` calls tracked Rust Mul in
blocks 14 and 15 and the already qualified Rust Div in block 16. The
ordinary path reaches separate shift, widening, checked narrowing and
long reduction components. No global allowance is introduced.

Mode `fmod-mul` requires that exact graph and emits only the private
`fmod-mul-witness/mul-12.o`. It proves the real .12 Rust body, its
fifth tracked-location argument, its single relocation to the weak
.12 `__multf3` provider, and no other data or code. The bare witness
flag is refused (`fmod-mul-naked`). Rebuild the exact isolated Forge
provider with `../asterinas-binary128-mul-oracle/emit-mul.sh` and
recreate that suite's existing `vectors.bin`. Run `run-tracked-mul.sh`
with the tracked witness, provider, vectors, LLVM reference, pinned
linker and a fresh directory. Both links pass all 140,826 inputs.
The Forge link rejects omission of either native object and rejects
an explicit second provider before linking. No LLVM input is present
in the Forge executable. Backend SHA-256:
`1de0da85190d2a98ee20e5111ff577f99365b85980126d877356af27b0f35503`.

## Native remainder link checkpoint

`fmod-stage` compiles the 152 selected original definitions (including
CGU-local copies) across 15 units. The exact source routes reach tracked Mul
at blocks 14/15 and Div at block 16, with the original caller-location
argument. `fmod-objects` saves the private object witnesses. In
`fmod-link-objects`, the 26 non-quad definitions shared with the previously
verified Div closure keep their original Div providers. The original fmod
and Div objects contain byte-identical code and identical relocation
records for each shared symbol.

Put the exact `primitive-objects` and `fmod-mul` replays under one provider
root; regenerate the isolated Forge Mul provider there with directory
`mul/`. Run `audit-native-stage.sh` with the full and deduplicated
`fmod-witness/` directories, the provider root, pinned `rust-lld`, and a
fresh output directory. Duplicates fail without the shared-owner selection.
With the selection, the real probe's only unresolved imports are
`__udivti3` and `__umodti3`; the candidate does not exist. No LLVM object
was supplied, and no end-to-end native pass is claimed.

The read-only `fmod-int` census finds 15 typed instances, 18 direct edges
and one inline assembly site: the original x86-64 `div` at block 1 of
`u128_by_u64_div_rem` (typed ID `9910058389224409623`), with the exact
RAX/RDX in/out and constrained divisor register. Qualify the original two
unsigned-wide roots and this exact assembly route independently before
re-running the fmod candidate. No generic assembly allowance, replacement
arithmetic routine, or weakened recursion guard is part of this step.

Intermediate link checkpoint backend SHA-256:
`209a9a6c27f30725e708595e8c802a2c13a1f33ddac85e333bb1a9e77a858441`.

## End-to-end native remainder

The previously unresolved `__udivti3` and `__umodti3` are now compiled
from the exact original owners in `fmod-int-objects`: 18 definitions
including local copies across eight original units. The verified
integer census gates lowering, not just the selected test runner. The
native .07 helper retains exactly one hardware `div` at the original
route; no generic assembly allowance or integer helper replacement
was needed. A zero divisor is outside the Rust source's defined
input domain and is not executed as a numeric probe.

Use `run-native.sh` with the `fmod-link-objects/fmod-witness/` directory,
`fmod-int-objects/fmod-int-witness/` directory, provider root described
above, pinned LLVM reference and linker, and a new output directory.
It requires unique providers for all four arithmetic roots and the
public fmod root, rejects an added competing weak integer provider
before link, audits the original native instruction, and checks the
unresolved pair with the integer objects deliberately omitted.
60,767 independent nonzero-divisor quotient/remainder cases passed on
separate Forge-only and LLVM-reference links. A wrong quotient was
rejected. Then 82,556 fmod cases passed on each link. The raw receipts
match, including the NaN outputs. Wrong zero sign and swapped limbs
failed with no receipt. The Forge fmod ELF has SHA-256
`dd887160f5a207d933ea4341388eb4d11890042c88b8d55fbc6751a248181d42`;
its receipt SHA-256 is
`ab46d66fe170c0b53fa9016bf69c49aa5775a4d3fe57a1fdff88e60c7cce6803`.

The backend SHA-256 for all current replays is
`8ec5e0fe696125cf853b6e689d1afafc51450923cb4b6ab63c70ce56d47c3a0f`.
The Forge numerical links have no LLVM object or fallback. This is not
full compiler-builtins archive acceptance, a guest boot, or a default
change.
