# Nov 9 Wide/SI/truncation-status integration

Scratch qualification on top of unified source
`d9cabdcfd8c4e49a67fa68524d391c37bcee9262`. It incorporates the independently
reviewed wide and SI sources (`30aa5405`, `b6ac077c`) and truncation status
(`83ca8c85`); none of these paths change the Asterinas default, global
compiler defaults, or the compiler-builtins archive admission rules.

One shared concrete local FnDef/Fn receiver check is used for exact signed
32-, 64- and 128-bit widening; the selected source root determines the
only allowed receiver. The SI and wide scopes retain their exact typed
closure and caller-location manifests. Truncation separately verifies the
public value ABI and the concrete Rust hidden-sret `FpResult<f128>` ABI
(including status offset), exact instance/hash, CTFE data and native
read-only records. The emit switches do not authorize any other scope.

| Forge-only ET_REL object | SHA-256 | Independent native results |
| --- | --- | --- |
| Wide i128/u128 → binary128 | `42b0671dcecda443af42205fbc0d786015a86892a017d2348691b4227029d7a5` | 1,312,244 round-to-nearest-even cases |
| SI i32/u32 both directions | `e58bcf3c3a5d02a3db17d205f0752ac9ef663068c03eec2ae798155db115c476` | 1,180,530 conversion cases |
| Trunc value + hidden-sret status | `6b6a2ea6e8db73724c2d3806d8c44eed39e56a22f4ed3ea059455324a12aefb0` | 393,216 raw encodings through both roots; bad layout / swapped limbs refused |

Each object matched its independently reviewed SHA and a second emission.
The same inputs reached the same results when linked separately against
the pinned LLVM reference archive; LLVM objects were not in candidate
links. Existing files refused overwrite. Both mixed-new and mixed-old
selectors and an emission switch without its matching scope refused
before writing an object. No scope left the normal compiler-builtins
recursive-lowering refusal intact.

For exact replay, run the pinned Alpine/capture commands under
`tests/asterinas-binary128-floatti-oracle`,
`tests/asterinas-binary128-si-oracle`, and
`tests/asterinas-binary128-trunc`. The newest truncate scope is
`trunc-object` in the shared `emit-quad-add.sh` capture fixture. Each
launcher uses the captured November 9 OSDK invocation, a fresh output
directory, and the exact guest source path. Do not substitute a prebuilt
LLVM runtime object in a candidate.

The same integrated backend reproduced all 15 previous object SHA-256
pins: Add, Sub, Mul, Compare, Narrow, Div, PowI, WideShift, all five width
objects, FixDI and FixTI (plus the three new objects in the table).
