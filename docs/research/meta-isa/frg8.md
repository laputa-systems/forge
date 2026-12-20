# FRG-8 — store forwarding across joins and dead by-value argument stores

Branch: `lane/frg8-forwarding` (base `d840bbb87f42fab4852773eee9c544f01e5ea72b`).

## Result

Forge's remaining XSH decode gap came from three ordinary optimizer gaps, not
from instruction selection or a new IR feature; a fourth attempted transform
was removed after review:

1. **Dead stores to a by-value `ByRef` parameter were kept.** LLVM marks an
   indirect by-value argument `dead_on_return`; the callee may read and modify
   the temporary during the call, but the caller never observes it afterwards.
   Forge's `ArgPurpose::ByRef` already carries that contract
   (`crates/forge-ir/src/types.rs:216`), but DSE did not use it. Decoders that
   advance a cursor in memory kept the final `index` store even when nothing
   read it or passed it to a call before returning.
2. **An attempted read-only-call copy elision was unsound and has been
   removed.** The earlier revision elided a by-value aggregate copy passed to a
   call when `fnattr` reported the parameter read-only and non-capturing.
   Independent review found three miscompiles in
   `crates/forge-opt/src/review_counterexamples.rs` (each returned 16 before
   optimization and 108 after): writes to the source between a fill's load and
   the first fill were not scanned; the callee can write the source through
   another aliasing argument; and the callee can write the source through a
   global. Requiring a whole-callee no-write summary and scanning from the
   earliest source load fixed those miscompiles, but the transform then had no
   measurable positive effect on XSH (it slightly increased `.text` and
   retired static instructions), so copy elision was removed entirely rather
   than kept as a risky special case. `indexed_eager_atom_value` still
   materializes its 32-byte payload in a stack slot; that gap is left for a
   sound implementation with callee effect summaries.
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
- `crates/forge-opt/src/memcpyopt.rs`: the reviewed `elide_readonly_call_copy_once`
  was removed entirely; `memcpyopt` is back to its original `HasMemOp`
  pipeline gate.
- `crates/forge-opt/src/lib.rs`: late pipeline includes `cse` then `dse` at O2
  and O3 after `cfg_simplify`; `review_counterexamples` is wired under
  `#[cfg(test)]`.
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

Forge emits `sub rsp,0x198`, spills arguments, and copies the 32-byte payload
with two 16-byte `vmovups` stores before calling `decode_row`; LLVM passes the
source pointer directly. The callee's dead `ByRef` stores are removed by DSE,
but the caller-side stack copy remains. The missing transformation is a
**sound read-only call copy elision** that also proves the callee writes no
memory aliasing the source; the earlier attempt did not and was removed after
review. This remains the 5.4%-of-cycles, 1.66x LLVM region named in the R0
census and is recorded as unresolved.

## Tests and fail-before evidence

Added 13 IR tests to `crates/forge-opt/src/tests_ir.rs`, 1 `sink` unit test in
`crates/forge-opt/src/sink.rs`, and 3 review-counterexample tests in
`crates/forge-opt/src/review_counterexamples.rs` (wired under `#[cfg(test)]`
in `crates/forge-opt/src/lib.rs`):

- `dead_stores_to_a_byref_argument_are_removed`
- `dead_byref_store_keeps_a_partially_overlapping_read`
- `dead_byref_store_keeps_store_seen_by_a_call`
- `dead_byref_store_stays_for_volatile_and_atomics`
- `dead_byref_store_stays_when_its_pointer_is_returned`
- `dead_byref_store_stays_in_a_loop_with_a_backedge_read`
- `struct_return_stores_are_not_dead_on_return`
- `dead_byref_store_stays_for_a_dynamic_pointer_offset`
- `readonly_call_copy_keeps_partial_fill_and_rejects_a_write_between`
- `readonly_call_copy_respects_volatile_fills_and_writer_callees`
- `readonly_call_copy_stays_for_an_unknown_import`
- `readonly_call_copy_stays_for_an_indirect_call`
- `readonly_call_copy_stays_for_a_recursive_callee`
- `sinks_a_nonvolatile_nontrapping_load_but_keeps_volatile_and_trapping_loads`
- `review_readonly_call_copy_source_written_between_load_and_first_fill`
- `review_readonly_call_copy_callee_writes_source_through_other_arg`
- `review_readonly_call_copy_callee_writes_source_global`

The DSE tests use the interpreter and `run_outcome`/`check_refines`
differential checks for partial overlap, aliasing/call visibility, volatile and
atomic exclusions, loop backedges, dynamic offsets, and struct-return
visibility. The copy-kept tests cover partial fills, volatile fills, unknown
imports/externs, indirect calls, and recursive callees. The sink test uses
interpreter differential execution on both branch paths and checks that
volatile and trapping loads stay in place. The three review counterexamples
return 16 in the original program and returned 108 under the earlier unsound
copy-elision transform; all now return 16.

Fail-before proof: before the review, reverting the original `dse.rs`,
`memcpyopt.rs` and `lib.rs` changes while keeping the new tests produced:

```text
test result: FAILED. 9 passed; 2 failed
failures:
  dead_stores_to_a_byref_argument_are_removed
  readonly_call_copy_is_elided_to_the_source_pointer
```

The `readonly_call_copy_is_elided_to_the_source_pointer` test was deleted with
the removed copy-elision transform; `dead_stores_to_a_byref_argument_are_removed`
remains the fail-before proof for `remove_dead_arg_stores`. The three review
counterexamples failed (16 vs 108) on the old unsound elision implementation
at `a072f73b` and pass after removal. The new sink test was also run against
the old `sinkable` condition and failed with `assertion failed: changed` at
`crates/forge-opt/src/sink.rs:396`, then passed after restoring the condition.

All tests were run with `nice -n 10`, `CARGO_INCREMENTAL=0`,
`RUSTFLAGS="-C target-feature=-crt-static"` and `-j6`:

| suite | command | result |
| --- | --- | --- |
| `forge-opt` | `cargo +nightly-2026-11-13 test --locked -j6 -p forge-opt` | `1173 passed; 0 failed; 4 ignored` |
| `forge-x86_64` + `forge-codegen` | `cargo +nightly-2026-11-13 test --locked -j6 -p forge-x86_64 -p forge-codegen` | exit 0, all 32 test binaries `0 failed` |
| `forge` | `cargo +nightly-2026-11-13 test --locked -j6 -p forge` | exit 0, all test binaries `0 failed` (1 ignored `zz_debug::debug_one`) |

## Measurements

Branch arm names: `base` is the pre-fix Forge build (rebuilt from `d840bbb8`
into `XROOT/base`), `forge` is this branch (`XROOT/forge`), and `llvm` is the
LLVM arm. Paired runs use `XROOT=.work/x-frg8 CORE=6 JOBS=6 ... run <suite> 3`
with the harness's `summarize-arms`; the final XSH development rerun after the
review removal used `BACKENDS="base forge"`, while the other suites used
`BACKENDS="llvm base forge"`. In every final run, `perf-gate-ready` reported
exit 75 (busy) before and after each of `xsh`, `xsh-crabc`, `frontend` and
`xsh-held-out`. All cycle ratios are therefore labelled **busy-host**, not
load-independent; `instructions:u` ratios are load-independent.

### Static size, instructions and stack traffic (`shape`)

| fixture | backend | `.text` bytes | instructions | stack loads | stack stores |
| --- | --- | ---: | ---: | ---: | ---: |
| xsh | llvm | 28,290,313 | 6,363,242 | 490,814 | 418,228 |
| xsh | base | 29,843,519 | 6,958,740 | 617,439 | 654,631 |
| xsh | forge | 29,698,495 | 6,924,486 | 612,023 | 649,717 |
| xsht | llvm | 41,645,913 | 8,857,035 | 703,739 | 596,739 |
| xsht | base | 34,398,479 | 8,037,574 | 709,593 | 741,764 |
| xsht | forge | 34,222,095 | 7,998,453 | 703,530 | 736,201 |
| xsh-crabc | llvm | 28,291,081 | 6,363,452 | 490,814 | 418,228 |
| xsh-crabc | base | 29,844,287 | 6,958,950 | 617,439 | 654,631 |
| xsh-crabc | forge | 29,699,263 | 6,924,696 | 612,023 | 649,717 |

`forge` is smaller than `base` and has fewer instructions, stack loads and
stack stores on all three binaries. XSH `.text` is 145,024 bytes smaller than
base; xsht is 176,384 bytes smaller.

### Paired work (`instructions:u`, load-independent)

XSH development suite, `summarize-arms` medians (base -> forge):

| workload | base instructions | forge instructions | ratio | earlier ratio (with copy elision) | cycle ratio (busy-host) |
| --- | ---: | ---: | ---: | ---: | ---: |
| json_lines_batch | 239,962,247 | 238,675,389 | 0.995 | 0.991 | 1.035 |
| fmt_batch | 66,722,252 | 66,619,349 | 0.998 | 0.997 | 1.044 |
| quote_batch | 11,829,257 | 11,770,202 | 0.995 | 0.994 | 0.983 |
| cli_repeated_parse | 19,833,926 | 19,763,498 | 0.996 | 0.994 | 0.980 |
| text_pad_batch | 43,080,783 | 43,015,044 | 0.998 | 0.997 | 1.014 |
| checksum_batch | 18,340,143 | 18,291,881 | 0.997 | 0.995 | 1.062 |
| mime_batch | 62,286,605 | 62,183,953 | 0.998 | 0.997 | 1.039 |

The earlier build with the unsound copy elision measured 0.991-0.997.
Dropping copy elision raises the ratios to 0.995-0.998: the removed transform
accounted for 0.09-0.37 percentage points of the base-to-forge instruction
reduction, or about 23-53% of the earlier gain (on `json_lines_batch`, the
removed gain is 891,175 retired instructions). The remaining 0.2-0.5% gain
comes from `ByRef` dead-store removal, late CSE/DSE, and load sinking.

XSH with Crabc memory functions (`xsh-crabc`, busy-host):

| workload | base instructions | forge instructions | ratio | cycle ratio (busy-host) |
| --- | ---: | ---: | ---: | ---: |
| json_lines_batch | 239,572,309 | 238,285,000 | 0.995 | 1.025 |
| fmt_batch | 66,610,323 | 66,507,171 | 0.998 | 0.992 |
| quote_batch | 11,720,772 | 11,661,428 | 0.995 | 0.993 |
| cli_repeated_parse | 19,834,201 | 19,763,644 | 0.996 | 1.065 |
| text_pad_batch | 42,973,741 | 42,908,038 | 0.998 | 0.964 |
| checksum_batch | 18,209,963 | 18,161,731 | 0.997 | 0.954 |
| mime_batch | 62,130,233 | 62,027,443 | 0.998 | 1.001 |

`xsht check` (frontend suite, busy-host):

| workload | base instructions | forge instructions | ratio | cycle ratio (busy-host) |
| --- | ---: | ---: | ---: | ---: |
| verify | 120,880,880 | 120,200,103 | 0.994 | 0.986 (CI 0.970-1.018) |
| util_linux | 206,858,465 | 205,790,647 | 0.995 | 0.990 (CI 0.976-0.998) |
| main | 3,804,002,649 | 3,796,979,606 | 0.998 | 0.993 (CI 0.914-1.075) |

Held-out suite (busy-host):

| workload | base instructions | forge instructions | ratio | cycle ratio (busy-host) |
| --- | ---: | ---: | ---: | ---: |
| text_wrap_unicode | 1,312,391,752 | 1,307,811,518 | 0.997 | 0.994 (CI 0.989-1.131) |
| ini_large_record | 95,990,505 | 95,240,905 | 0.992 | 0.982 (CI 0.608-0.993) |
| json_path_ops | 70,501,780 | 70,269,965 | 0.997 | 1.016 (CI 1.007-1.020) |

Every XSH development, `xsht check`, and held-out workload retires fewer
instructions than base; held-out `.text` is smaller than base. Cycle ratios are
reported as measured and are not used as the acceptance signal where the host
was busy.

### Compile instruction cost

`harness.sh compile-cost` with `BACKENDS="llvm forge"` (Forge plugin is this
branch's `.work/plugin/release/librustc_codegen_forge.so`):

| program | LLVM instructions | Forge instructions | Forge/LLVM | LLVM task_ms | Forge task_ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| binary_trees | 815,165,321 | 632,329,216 | 0.776 | 212.6 | 158.2 |
| dyn_dispatch | 1,023,743,404 | 679,337,986 | 0.664 | 270.7 | 164.6 |
| fannkuch | 941,992,705 | 680,345,623 | 0.722 | 243.5 | 172.3 |
| fibonacci | 702,558,438 | 569,765,145 | 0.811 | 185.9 | 143.7 |
| hashmap | 1,773,943,405 | 877,481,638 | 0.495 | 444.7 | 272.0 |
| mandelbrot | 733,801,275 | 586,734,293 | 0.800 | 182.9 | 137.4 |
| matmul | 987,512,817 | 660,164,174 | 0.669 | 238.2 | 164.5 |
| nbody | 1,094,912,267 | 660,550,539 | 0.603 | 236.8 | 153.2 |
| push_bytes | 876,526,850 | 645,276,856 | 0.736 | 214.8 | 160.1 |
| sieve | 799,569,854 | 610,537,391 | 0.764 | 197.6 | 146.1 |
| sort | 3,548,458,236 | 1,139,811,518 | 0.321 | 915.7 | 335.2 |
| spectral_norm | 1,043,888,418 | 684,828,793 | 0.656 | 246.7 | 161.4 |
| strings | 1,137,823,268 | 701,589,635 | 0.617 | 268.9 | 166.7 |
| threaded_interp | 757,662,945 | 606,473,719 | 0.800 | 177.1 | 132.4 |
| **total** | **16,237,559,203** | **9,735,226,526** | **0.600** | **4,036.1** | **2,467.8** |

Forge compile instruction cost remains about 60% of LLVM's on this suite; no
base compile-cost pair was captured because the pre-fix plugin was replaced
during the paired binary builds. The task_ms column is busy-host and noisy;
the instruction ratios are load-independent. The optimizer passes are
O(function size) and do not change compile-time asymptotics.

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
- The read-only call copy elision is gone and remains unimplemented. The
  removed version had three soundness holes recorded in
  `crates/forge-opt/src/review_counterexamples.rs`; a sound replacement needs
  whole-callee effect summaries (writes through other arguments and globals)
  and a scan starting from the earliest source load.
- All cycle ratios (including `frontend` and `xsh-held-out`) were measured
  while `perf-gate-ready` reported busy (exit 75) before and after each run;
  they are labelled busy-host and are not a clean idle-host result.
- The lane brief says not to push, while the orchestration preamble requires
  the reviewed lane branch to be pushed before terminal handoff; no push has
  been performed. This needs the parent's decision.
