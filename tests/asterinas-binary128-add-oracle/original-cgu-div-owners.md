# Nov 9 original-CGU Div owner receipt

This is a diagnostic, not Div lowering or archive admission. It runs the
existing trusted scratch checks, inspects three local compiler items before
IR preparation, and terminates intentionally without producing an object or
archive. It does not validate the shared normalize, widen/shift, or data
dependencies needed by the eventual native body.

Pin: the same Nov 9 rustc and compiler-builtins invocation used by the
[original-CGU comparison replay](../asterinas-binary128-cmp-oracle/README.md).
With the private scratch root, trusted checker and musl backend built for
this source, invoke `audit-original-cgu-div.sh` with the capture,
scratch root, backend, checker, and one of the following modes:

- `div`: three owners and two resolved direct bb0 calls, then `QDI_END`.
- `div-wrong-cgu`: the same input with one codegen unit; refuse before
  owner proof or lowering.
- `div-naked`: request the diagnostic without scratch admission; refuse.
- `default`: omit all scratch flags and preserve recursive-lowering refusal.
- `staged`: omit the diagnostic; the staged integer ABI guard still fires
  and the diagnostic does not appear. The first failing item varies with
  codegen scheduling (quad Add and quad Pow in the observed controls).

The verified receipt was:

| Item | Original Forge CGU | Linkage / visibility | ABI |
| --- | --- | --- | --- |
| `__divtf3` | .06 | WeakAny / Default | C |
| `float::div::__divtf3` | .14 | External / Hidden | C |
| `float::div::div::<f128>` | .14 | Internal / Default | Rust |

Each boundary takes two direct 16-byte, 16-aligned scalar `f128` arguments
and returns direct scalar `f128`, without variadic or unwind support. The
resolved edges are public root → C wrapper → Rust worker. The pure LLVM
reference’s CGU placements must not substitute for these Forge owners.

Backend SHA-256:
`f6f1f556a326cfcd6a18dcd5a3ec080851033f6653d9e62501d3eb3cd23ad31f`.
Positive stderr SHA-256:
`ae7e218cbcf8ee6c1a633234880a49a0f7237ee71d561c4cbd7efcd143d34756`.

## Shared helper diagnostic

Use `audit-original-cgu-div-shared.sh` with the same four paths and one of
`div-shared`, `div-shared-wrong-cgu`, `div-shared-naked`, or `div`.
The extension resolves seven exact MIR calls and verifies each callee's ABI
against its pinned typed manifest row. It inventories, but never creates or
reassigns, original MonoItem owners. Each helper had exactly one owner:

| Helper | Original Forge CGU | Linkage / visibility |
| --- | --- | --- |
| f128's integer normalize helper | .00 | External / Default |
| u128 widen_mul | .00 | External / Default |
| Div next_guess::<u128> | .14 | Internal / Default |
| u256 shift | .00 | External / Default |

The two worker normalize calls, the worker and two next_guess widen calls,
the worker's next_guess call, and its u256 shift call match their existing
layouts, including the tuple and u256 aggregate return modes. This inventory
does not validate native relocations, lower Div, or qualify any provider.

Wrong CGU count and a naked shared selector were refused; the original
owner-only receipt was byte-identical when the shared selector was unset.
All four cases produced only stdout/stderr and no objects or archive.

Backend SHA-256:
`b4f289440d9f0d15356ee08dba009c53a9f0edbc038d3b72fc5c20ee2cc4f017`.
Shared positive stderr SHA-256:
`94cee27477520fe55985dc7e443dcad7993ec6fa90d415acdc922b1f754bcce4`.
