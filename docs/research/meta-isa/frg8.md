# FRG-8 — store forwarding across joins and dead by-value argument stores

Branch: `lane/frg8-forwarding` (base `d840bbb87f42fab4852773eee9c544f01e5ea72b`).

## Result

Forge's remaining XSH decode gap came from four ordinary optimizer gaps, not
from instruction selection or a new IR feature:

1. **Dead stores to a by-value `ByRef` parameter were kept.** LLVM marks an
   indirect by-value argument `dead_on_return`; the callee may read and modify
   the temporary during the call, but the caller never observes it afterwards.
   Forge's `ArgPurpose::ByRef` already carries that contract
   (`crates/forge-ir/src/types.rs:216`), but DSE did not use it. Decoders that
   advance a cursor in memory kept the final `index` store even when nothing
   read it or passed it to a call before returning.
2. **A by-value aggregate copy passed to a read-only call was not elided.**
   `indexed_eager_atom_value` copied a 32-byte payload into a stack slot in two
   16-byte stores and passed the slot to `decode_row`, although `decode_row`
   only reads it and does not capture the pointer. LLVM passes a pointer to the
   source aggregate directly; Forge materialized the copy on every call.
3. **No late CSE/DSE after `cfg_simplify`.** Join and tail-duplication cleanup
   exposed loads of values already in scope and stores with no remaining
   observer, but the late pipeline went straight from `cfg_simplify` to
   `heap2stack`. Re-running `cse` and `dse` there removes the reloads and the
   now-dead stores before layout.
4. **`sink` only moved `readonly` loads.** The length load after the
   `raw`/`finish` join in `decode_variant` was used only on the unverified arm;
   it was hoisted before the verified check and remained on the hot verified
   path. A non-volatile, `notrap` load has no effect on the arm that does not
   execute it, and `sink`'s existing `loads_ok` check already guarantees no
   memory effect or call lies between it and the branch.

The general fix is in `crates/forge-opt`:

- `crates/forge-opt/src/dse.rs`: `remove_dead_arg_stores` (liveness of byte
  ranges of entry `ArgPurpose::ByRef` `noalias` parameters, taint escape check,
  worklist over RPO, volatile/atomic/call/memop/fence barriers, dynamic-offset
  refusal). `run` calls `run_slots` then `remove_dead_arg_stores`.
- `crates/forge-opt/src/memcpyopt.rs`: `elide_readonly_call_copies` ->
  `elide_readonly_call_copy_once`, using `fnattr::Summary::{arg_readonly,
  arg_nocapture}` to rewrite a fully covered stack-slot fill to a pointer to
  the source region. The wrapper recomputes slot uses between transformations.
- `crates/forge-opt/src/lib.rs`: late pipeline includes `cse` then `dse` at O2
  and O3 after `cfg_simplify`; `memcpyopt` now requires `HasStoreOrMemOp`
  because its read-only-call pattern uses plain stores, not `MemOp::Copy`.
- `crates/forge-opt/src/sink.rs`: `sinkable` accepts non-volatile `notrap`
  loads when `loads_ok` holds (no memory/call/synchronization after the load
  before the branch).

No benchmark-specific pattern and no IR semantic change was needed.

## Reproducers and named missing transformations

All repro commands use the built plugin with the working invocation:

```sh
P=$PWD/.work/plugin/release/librustc_codegen_forge.so
RUSTFLAGS="-C target-feature=-crt-static" \
FORGE_PRINT_AFTER=compact FORGE_PRINT_FUNC=decode_variant \
rustc +nightly-2026-11-13 --edition=2021 -O -Cpanic=abort \
  -Ctarget-cpu=x86-64-v3 --crate-type=lib \
  -Zcodegen-backend=$P /tmp/cursor_repro.rs --emit=obj -o /tmp/cursor_repro.o
```

### Decode region (`ExprView::decode*`)

`/tmp/cursor_repro.rs`:

```rust
pub struct Cursor<'a> { words: &'a [u32], index: usize, verified: bool }
impl<'a> Cursor<'a> {
    #[inline(always)]
    fn raw(&mut self) -> Result<u32, &'static str> {
        if self.verified {
            let value = unsafe { *self.words.get_unchecked(self.index) };
            self.index += 1;
            return Ok(value);
        }
        let value = self.words.get(self.index).copied().ok_or("full IR payload ended early")?;
        self.index += 1;
        Ok(value)
    }
    #[inline(always)]
    fn finish(self) -> Result<(), &'static str> {
        if self.verified { return Ok(()); }
        if self.index == self.words.len() { Ok(()) } else { Err("trailing") }
    }
}
#[inline(never)]
pub fn decode_variant(mut cursor: Cursor<'_>) -> Result<(u32,u32), &'static str> {
    let a = cursor.raw()?;
    let b = cursor.raw()?;
    cursor.finish()?;
    Ok((a,b))
}
```

Missing transformations, named:

- **dead stores to `DeadOnReturn`/`ByRef` arguments** (`remove_dead_arg_stores`):
  the final `store v1+16` after the second `raw` was dead.
- **late CSE/DSE across joins** (`pipeline_late` `cse`, `dse`): reloads at the
  join after `cfg_simplify` were not forwarded from earlier loads/stores.
- **sinking non-volatile `notrap` loads into the one arm that uses them**
  (`sink`): the length load `load.i64 notrap v1+8` in the join was only used
  by the unverified check, but executed on verified decodes too.

After the fix, `decode_variant` IR has no dead index store and the length load
is inside the `block6` (`!verified`) arm; x86-64 at the verified fast path no
longer executes the length load. The Forge `decode_variant` is 0x76 bytes vs
LLVM's 0x80 bytes on this reproducer. Remaining ordinary differences: Forge
still reloads `v1+8` in the unverified arm instead of reusing the first check's
load, repeats `test cl,cl` after the join, and keeps a 16-bit jump table with
a prologue that pushes callee-saved registers in `decode_row`; those are
separate register-allocation/jump-table issues and were not changed here.

The XSH disassembly before the fix showed the same shape: a second `load
v1+8` after the `raw` join, and the trailing cursor index store in each
variant. The R0 census attributes 7.2% of Forge cycles (1.13x LLVM) to this
region; the reproducer names the exact missing transformations rather than
special-casing XSH.

### `indexed_eager_atom_value`

`/tmp/widecopy_repro.rs`:

```rust
#[derive(Clone, Copy)]
pub struct Cursor<'a> { pub words: &'a [u32], pub index: usize, pub verified: bool }
#[derive(Clone, Copy)]
pub struct Payload<'a> { pub store: &'a u64, pub cursor: Cursor<'a> }
#[inline(never)]
pub fn decode_row(_store: &u64, mut c: Cursor<'_>) -> u32 {
    if c.verified { return 0; }
    let a = c.words.get(c.index).copied().unwrap_or(0);
    c.index += 1;
    let b = c.words.get(c.index).copied().unwrap_or(0);
    c.index += 1;
    a.wrapping_add(b).wrapping_add(c.index as u32)
}
#[inline(always)]
pub fn decode(p: Payload<'_>) -> u32 { decode_row(p.store, p.cursor) }
#[inline(never)]
pub fn indexed_eager_atom_value(store: &u64, p: Payload<'_>) -> u32 { decode(p) + *store as u32 }
#[no_mangle]
pub extern "C" fn entry(store: &u64, p: Payload<'_>) -> u32 { indexed_eager_atom_value(store, p) }
```

Before, Forge emitted `sub rsp,0x198`, spilled arguments, and copied the
32-byte payload with two 16-byte `vmovups` stores before calling `decode_row`;
LLVM used one 32-byte `vmovups ymm` move and no stack copy. The missing
transformations were **read-only call copy elision** (`elide_readonly_call_copies`,
using the existing `fnattr` summary's `readonly` + `nocapture` facts) and the
callee's **`ByRef` dead stores**. After the fix Forge emits:

```asm
push rbx
mov  rbx,rdi
mov  rdi,[rsi]
add  rsi,0x8
call decode_row
mov  rcx,[rbx]
add  eax,ecx
pop  rbx
ret
```

matching LLVM's no-copy call sequence. This is the 5.4%-of-cycles, 1.66x LLVM
region named in the R0 census.

## Tests and fail-before evidence

Added 11 IR tests to `crates/forge-opt/src/tests_ir.rs` and 1 `sink` unit test
in `crates/forge-opt/src/sink.rs`:

- `dead_stores_to_a_byref_argument_are_removed`
- `dead_byref_store_keeps_a_partially_overlapping_read`
- `dead_byref_store_keeps_store_seen_by_a_call`
- `dead_byref_store_stays_for_volatile_and_atomics`
- `dead_byref_store_stays_when_its_pointer_is_returned`
- `dead_byref_store_stays_in_a_loop_with_a_backedge_read`
- `struct_return_stores_are_not_dead_on_return`
- `readonly_call_copy_is_elided_to_the_source_pointer`
- `readonly_call_copy_keeps_partial_fill_and_rejects_a_write_between`
- `dead_byref_store_stays_for_a_dynamic_pointer_offset`
- `readonly_call_copy_respects_volatile_fills_and_writer_callees`
- `sinks_a_nonvolatile_nontrapping_load_but_keeps_volatile_and_trapping_loads`

The DSE/copy tests use the interpreter and `run_outcome`/`check_refines`
differential checks for partial overlap, aliasing/call visibility, volatile and
atomic exclusions, loop backedges, dynamic offsets, and struct-return
visibility. The sink test uses interpreter differential execution on both
branch paths and checks that volatile and trapping loads stay in place.

Fail-before proof: reverting `dse.rs`, `memcpyopt.rs` and `lib.rs` changes while
keeping the new tests produced:

```text
test result: FAILED. 9 passed; 2 failed
failures:
  dead_stores_to_a_byref_argument_are_removed
  readonly_call_copy_is_elided_to_the_source_pointer
```

The implementation was restored (`/tmp/frg8-opt.patch` was applied back). The
new sink test was also run against the old `sinkable` condition and failed with
`assertion failed: changed` at `crates/forge-opt/src/sink.rs:396`, then passed
after restoring the condition.

All tests were run with `nice -n 10`, `CARGO_INCREMENTAL=0`,
`RUSTFLAGS="-C target-feature=-crt-static"` and `-j6`:

| suite | command | result |
| --- | --- | --- |
| `forge-opt` | `cargo +nightly-2026-11-13 test --locked -j6 -p forge-opt` | `1168 passed; 0 failed; 4 ignored` |
| `forge-x86_64` + `forge-codegen` | `cargo +nightly-2026-11-13 test --locked -j6 -p forge-x86_64 -p forge-codegen` | all binaries `0 failed` (`forge-codegen` 127, `forge-x86_64` 147 unit + integration suites) |
| `forge` | `cargo +nightly-2026-11-13 test --locked -j6 -p forge` | exit 0, all test binaries `0 failed` (1 ignored `zz_debug::debug_one`) |

## Measurements

Branch arm names: `base` is the pre-fix Forge build (`.work/x/forge` /
`.work/x/crabc-forge`), `forge` is this branch; `llvm` is the LLVM arm. All
paired runs used `XROOT=.work/x-frg8 BACKENDS="llvm base forge" CORE=6
JOBS=6 ... run <suite> 3` with the harness's `summarize-arms`. `perf-gate-ready`
reported exit 75 (busy) **before** the paired `xsh` and `xsh-crabc` runs and 0
(idle) after; `frontend` and `xsh-held-out` were idle before and after. Cycle
ratios for `xsh` and `xsh-crabc` are therefore labelled **busy-host**, not
load-independent.

### Static size, instructions and stack traffic (`shape`)

| fixture | backend | `.text` bytes | instructions | stack loads | stack stores |
| --- | --- | ---: | ---: | ---: | ---: |
| xsh | llvm | 28,290,313 | 6,363,242 | 490,814 | 418,228 |
| xsh | base | 29,843,519 | 6,958,740 | 617,439 | 654,631 |
| xsh | forge | 29,694,207 | 6,923,050 | 611,738 | 647,567 |
| xsht | llvm | 41,645,913 | 8,857,035 | 703,739 | 596,739 |
| xsht | base | 34,398,479 | 8,037,574 | 709,593 | 741,764 |
| xsht | forge | 34,210,959 | 7,995,665 | 703,163 | 733,914 |
| xsh-crabc | llvm | 28,291,081 | 6,363,452 | 490,814 | 418,228 |
| xsh-crabc | base | 29,844,287 | 6,958,950 | 617,439 | 654,631 |
| xsh-crabc | forge | 29,694,975 | 6,923,260 | 611,738 | 647,567 |

`forge` is smaller than `base` and has fewer instructions, stack loads and
stack stores on all three binaries. XSH `.text` is 149,312 bytes smaller than
base; xsht is 187,520 bytes smaller.

### Paired work (`instructions:u`, load-independent)

XSH development suite, `summarize-arms` medians (base -> forge):

| workload | base instructions | forge instructions | ratio | cycle ratio (busy-host) |
| --- | ---: | ---: | ---: | ---: |
| json_lines_batch | 239,962,435 | 237,784,402 | 0.991 | 0.996 |
| fmt_batch | 66,722,412 | 66,504,836 | 0.997 | 1.000 |
| quote_batch | 11,829,286 | 11,752,400 | 0.994 | 0.980 |
| cli_repeated_parse | 19,833,990 | 19,721,234 | 0.994 | 0.987 |
| text_pad_batch | 43,080,939 | 42,958,528 | 0.997 | 0.964 |
| checksum_batch | 18,340,298 | 18,243,911 | 0.995 | 1.035 |
| mime_batch | 62,286,665 | 62,127,271 | 0.997 | 1.005 |

XSH with Crabc memory functions (`xsh-crabc`, busy-host at start):

| workload | base instructions | forge instructions | ratio | cycle ratio (busy-host) |
| --- | ---: | ---: | ---: | ---: |
| json_lines_batch | 239,572,277 | 237,394,058 | 0.991 | 1.016 |
| fmt_batch | 66,610,317 | 66,392,470 | 0.997 | 0.986 |
| quote_batch | 11,720,767 | 11,643,660 | 0.993 | 0.997 |
| cli_repeated_parse | 19,834,205 | 19,721,319 | 0.994 | 1.003 |
| text_pad_batch | 42,973,699 | 42,851,172 | 0.997 | 1.005 |
| checksum_batch | 18,209,924 | 18,113,427 | 0.995 | 0.997 |
| mime_batch | 62,130,235 | 61,970,715 | 0.997 | 1.007 |

`xsht check` (frontend suite, idle host):

| workload | base instructions | forge instructions | ratio | cycle ratio |
| --- | ---: | ---: | ---: | ---: |
| verify | 120,880,928 | 120,205,036 | 0.994 | 0.988 (CI 0.958-1.003) |
| util_linux | 206,857,141 | 205,681,858 | 0.994 | 1.009 (CI 0.995-1.012) |
| main | 3,803,667,493 | 3,796,419,133 | 0.998 | 1.007 (CI 0.967-1.013) |

Held-out suite (idle host):

| workload | base instructions | forge instructions | ratio | cycle ratio |
| --- | ---: | ---: | ---: | ---: |
| text_wrap_unicode | 1,312,391,708 | 1,307,970,039 | 0.997 | 1.005 (CI 1.000-1.005) |
| ini_large_record | 95,990,175 | 95,217,503 | 0.992 | 1.005 (CI 1.004-1.008) |
| json_path_ops | 70,501,517 | 70,176,766 | 0.995 | 0.994 (CI 0.987-0.996) |

Every XSH development, `xsht check`, and held-out workload retires fewer
instructions than base; held-out `.text` is smaller than base. Cycle ratios are
reported as measured and are not used as the acceptance signal where the host
was busy.

### Compile instruction cost

`harness.sh compile-cost` with `BACKENDS="llvm forge"` (Forge plugin is this
branch's `.work/plugin/release/librustc_codegen_forge.so`):

| program | LLVM instructions | Forge instructions | Forge/LLVM | LLVM task_ms | Forge task_ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| binary_trees | 815,433,227 | 632,507,922 | 0.776 | 270.2 | 115.2 |
| dyn_dispatch | 1,023,930,150 | 679,511,784 | 0.664 | 194.6 | 115.1 |
| fannkuch | 941,946,468 | 680,625,657 | 0.723 | 174.5 | 128.7 |
| fibonacci | 702,289,329 | 569,938,633 | 0.812 | 128.8 | 97.1 |
| hashmap | 1,774,444,341 | 876,517,656 | 0.494 | 304.7 | 158.5 |
| mandelbrot | 733,524,471 | 586,799,494 | 0.800 | 132.2 | 97.3 |
| matmul | 987,808,852 | 660,519,224 | 0.669 | 173.6 | 117.5 |
| nbody | 1,094,703,604 | 660,669,328 | 0.604 | 167.9 | 113.5 |
| push_bytes | 876,264,236 | 645,367,120 | 0.737 | 164.0 | 116.6 |
| sieve | 799,061,289 | 610,649,369 | 0.764 | 139.9 | 108.7 |
| sort | 3,550,577,977 | 1,137,557,200 | 0.320 | 625.2 | 187.2 |
| spectral_norm | 1,044,002,729 | 684,929,624 | 0.656 | 179.5 | 118.0 |
| strings | 1,137,360,444 | 701,568,166 | 0.617 | 203.2 | 127.7 |
| threaded_interp | 757,700,366 | 606,621,797 | 0.801 | 135.0 | 104.3 |
| **total** | **16,239,047,483** | **9,733,782,974** | **0.599** | **2,993.3** | **1,705.4** |

Forge compile instruction cost remains about 60% of LLVM's on this suite; no
base compile-cost pair was captured because the pre-fix plugin was replaced
during the paired binary builds. The optimizer passes are O(function size) and
do not change compile-time asymptotics.

## What remains, and residual risks

- The increasing share of XSH startup/frontend (1.10x, 17% of Forge cycles) is
  only partly addressed: the decode-region fixes reduce the relevant work and
  `xsht check` instructions by 0.4-0.6%, but the remaining frontend gap was not
  isolated to one region.
- `ExprView::decode_row` still has a 16-bit jump table and callee-saved
  prologue pushes compared with LLVM's 32-bit table; `decode_variant` still
  reloads the cursor length in the unverified arm and repeats `test cl,cl`
  after the join. Those are ordinary register-allocation/CFG-layout gaps left
  for following work.
- Spill count was reduced indirectly (smaller stack traffic on xsh/xsht) but
  no dedicated spill-register allocator change was made.
- The `dse` liveness implementation is deliberately conservative: any
  candidate with more than 16 entry `ByRef` args, dynamic pointer arithmetic
  on the parameter, a non-decomposable access, a `MemOp`, an atomic access, a
  volatile store, a fence, or a non-`nocapture` call keeps the store. It only
  removes stores that have no reader on any path to return.
- `elide_readonly_call_copy_once` requires a single block with all fills in
  the call block, complete coverage, the same source base/delta, nonvolatile
  source loads, and no intervening memory effects; partial or dynamic fills are
  left for other passes.
- Cycle ratios on `xsh` and `xsh-crabc` were measured while `perf-gate-ready`
  reported busy (exit 75) at the start of each run; those ratios are labelled
  busy-host and are not a clean idle-host result.
- The lane brief says not to push, while the orchestration preamble requires
  the reviewed lane branch to be pushed before terminal handoff; no push has
  been performed. This needs the parent's decision.
