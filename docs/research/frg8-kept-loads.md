# FRG-8: why XSH's loads stay

The first step of FRG-8: `FORGE_KEPT_LOADS` (see "Why a load stays" in
[`engineering-notes.md`](../engineering-notes.md)) run over XSH's release
profile, and what it says about the ticket's three regions.

## Method

- XSH `778939ea`, `cargo build --release -p xsh -p xsht` through `forge` for
  `x86_64-unknown-linux-musl` with `-Ctarget-cpu=x86-64-v3` and
  `debug=line-tables-only`, on `nightly-2026-11-09`. The standard library is
  rustup's, compiled by LLVM: its functions are in no report.
- Programs: `xsh` on the seven development workloads of the ticket
  (`json_lines_batch`, `fmt_batch`, `quote_batch`, `cli_repeated_parse`,
  `text_pad_batch`, `checksum_batch`, `mime_batch`) without the prepared
  cache, and `xsht check dev/main.xsh`.
- Weight: **data reads executed**, from `callgrind --cache-sim=yes`. The reads
  of a function on one source line are shared equally among the loads the
  report has there. That is an estimate of how often a load runs: several
  loads of a line do not run equally often, and reloads from the stack on the
  line are counted with them. It is not a count of cycles, and no cycle
  figure follows from it.
- Regions, by symbol: `indexed_eager_atom_value`; `ExprView` with `decode`;
  and for the frontend `sema`, `signature`, `registry`, `symbol`, `parser`,
  `lexer` or `syntax`, as in the ticket's profile.

## Ranking

Loads, and their share of the region's weighted reads:

| reason | all of `xsh` | startup and frontend | `ExprView::decode*` | `indexed_eager_atom_value` | `xsht check` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `first_access` | 567,097 / 71.5% | 181,816 / 73.5% | 3,276 / 62.3% | 61 / 66.4% | 622,055 / 81.8% |
| `call` | 83,464 / 9.7% | 24,339 / 3.1% | 197 / 0.5% | 6 / 29.9% | 99,518 / 4.6% |
| `one_path` | 82,264 / 6.5% | 24,353 / 6.2% | 696 / 12.7% | 0 | 89,718 / 3.2% |
| `own_loop` | 42,083 / 4.7% | 16,427 / 5.8% | 0 | 0 | 48,313 / 3.2% |
| `atomic` | 8,652 / 2.8% | 415 / 0.8% | 0 | 0 | 8,954 / 3.2% |
| `meets_above` | 8,999 / 1.1% | 2,957 / 3.9% | 124 / 2.9% | 0 | 13,118 / 0.4% |
| `late` | 8,718 / 0.9% | 2,574 / 0.2% | 342 / 12.2% | 0 | 10,930 / 0.4% |
| `alias` | 67,701 / 0.8% | 20,022 / 3.3% | 0 | 2 / 0.0% | 57,586 / 2.1% |
| `barrier` | 13,149 / 0.5% | 3,528 / 0.6% | 0 | 1 / 0.0% | 15,460 / 0.3% |
| `limit` | 11,263 / 0.5% | 8,555 / 1.1% | 0 | 0 | 13,856 / 0.1% |
| `same_value_above` | 9,243 / 0.3% | 3,226 / 0.7% | 151 / 7.1% | 0 | 9,999 / 0.4% |
| `copied` | 6,135 / 0.2% | 1,365 / 0.0% | 4 / 0.0% | 0 | 6,590 / 0.1% |
| `part_known` | 3,062 / 0.1% | 1,014 / 0.2% | 1 / 0.6% | 1 / 3.7% | 5,016 / 0.0% |
| `opaque` | 6,063 / 0.1% | 1,400 / 0.1% | 0 | 0 | 6,897 / 0.1% |
| `unknown` | 4,549 / 0.1% | 957 / 0.1% | 1 / 0.0% | 0 | 5,005 / 0.1% |
| `several_stores` | 1,738 / 0.1% | 751 / 0.3% | 40 / 0.0% | 0 | 1,876 / 0.1% |
| `late_moved` | 990 / 0.0% | 350 / 0.0% | 18 / 1.7% | 0 | 1,158 / 0.0% |
| `type` | 2,037 / 0.0% | 854 / 0.0% | 0 | 0 | 2,425 / 0.0% |
| `part_overwritten` | 454 / 0.0% | 122 / 0.0% | 0 | 0 | 510 / 0.0% |
| `volatile` | 73 / 0.0% | 0 | 0 | 0 | 82 / 0.0% |

Loads, weighted reads, spills and reloads left by the register allocator:

| | loads | reads | spills | reloads |
| --- | ---: | ---: | ---: | ---: |
| all of `xsh` | 927,734 | 193,828,309 | 294,589 | 387,156 |
| startup and frontend | 295,025 | 5,414,447 | 83,921 | 121,925 |
| `ExprView::decode*` | 4,850 | 4,568,398 | 626 | 696 |
| `indexed_eager_atom_value` | 71 | 1,048,753 | 3 | 8 |
| `xsht check` | 1,019,066 | 814,452,571 | 318,033 | 420,128 |

Two thirds of the loads and more of the reads are first accesses: a program
has to read its data once, and no forwarding removes them. Of the rest:

- `call`, `one_path` and `own_loop` are the largest by reads in the whole
  program, and the least direct to act on. Removing a `call` needs to know
  what the callee writes (often it fills the very place), and `one_path` needs
  a load added on the other path. In `indexed_eager_atom_value` the call is
  `LoweredValue::clone`, which fills the slot that is then read.
- In both decode regions the largest reason with nothing left in the way is
  `late`: `ExprView::decode*` and the rest of the indexed decoder read the
  fields of the decoder and of its cursor (`words`, `index`, `verified`) again
  where a register has them. The last `cse` at O2 and O3 runs before the last
  `jump_thread`, `sink` and `cfg_simplify`, so what those expose is not
  forwarded.
- `same_value_above` comes next in `ExprView::decode*`: one value on every
  path, dropped because a path writes memory elsewhere.
- Spills are not where the decoder loses: 626 spills and 696 reloads in 93
  functions. The frontend has 83,921 and 121,925.

## The change this supports

Run `cse` once more at the end of the late pipeline at O2 and O3, after the
last `cfg_simplify`. The report runs exactly that on a copy of each final
body, so the number is measured and not estimated: it removes 8,718 of the
927,734 loads of `xsh` (2,574 in the frontend, 342 of 4,850 in
`ExprView::decode*`, 611 of 28,849 in the rest of the indexed decoder, none in
`indexed_eager_atom_value`), and 10,930 of 1,019,066 in `xsht`. Loads that `cse`
would only move to another block (`late_moved`, 990 in `xsh`) are not in these
numbers. By weight the 8,718 are 0.9% of `xsh`'s reads, 12.2% of
`ExprView::decode*`'s and 14.4% of the rest of the decoder's. What the change
does to run time, code size and compile time is measured below.

## Measured: the change is not worth having

`cse`, `dce` and `cfg_simplify` once more after the last `cfg_simplify`
("full"), and the same with `cse` replacing nothing but loads ("loads only"),
on XSH's release profile with stock musl. Four CPUs of a shared Intel Xeon at
2.1 GHz without hardware counters, so there are no cycles here: instructions
are callgrind's, times are user plus system CPU on one pinned core.

| program | instructions, millions | full | loads only | Forge / LLVM |
| --- | ---: | ---: | ---: | ---: |
| `json_lines_batch` | 241.6 | -0.18% | -0.08% | 1.09 |
| `fmt_batch` | 62.0 | -0.32% | -0.15% | 1.15 |
| `quote_batch` | 12.7 | -0.63% | -0.50% | 1.08 |
| `cli_repeated_parse` | 21.1 | -0.04% | +0.01% | 1.06 |
| `text_pad_batch` | 38.5 | -0.14% | +0.01% | 1.13 |
| `checksum_batch` | 19.0 | -0.24% | -0.06% | 1.11 |
| `mime_batch` | 2,560.0 | 0.00% | 0.00% | 1.09 |
| `text_wrap_unicode` (held out) | 1,285.9 | +0.32% | -0.08% | 1.09 |
| `ini_large_record` (held out) | 100.8 | -0.08% | -0.04% | 1.16 |
| `json_path_ops` (held out) | 67.9 | -0.12% | -0.04% | 1.07 |
| `xsht check dev/main.xsh` | 5,032.1 | -0.06% | -0.04% | 1.19 |

CPU time, new over old, geometric mean of the programs with a 95% interval.
Two copies of one program can differ by 1.5% for as long as they exist, so
each block of runs made two fresh copies of either program, and a copy counts
once:

| | full | old against old | loads only | old against old |
| --- | --- | --- | --- | --- |
| suite | 0.996 [0.995, 0.997] and 0.995 [0.994, 0.996] | 1.002 and 0.999 | 0.999 [0.998, 1.001] | 1.000 |
| held out | 1.009 [1.006, 1.013] | 0.997 [0.989, 1.002] | 0.999 [0.991, 1.006] | 1.006 |

`xsht check` did not move: 0.996 and 1.003 for two copies, 35 runs each.
`rustc -O` on `regex-syntax` executes 1.0% more instructions with the full pass and 0.9% more with loads
only; the text of `xsh` is 0.12% and 0.05% smaller.

The loads that go were cheap, and what replaces them is a register held for
longer: data reads fall by 0.0 to 0.6%, and data writes rise in most programs.
The full pass also costs `text_wrap_unicode` 5.7 million instructions in
`lowered_str_method_value`, with the same number of loads. Loads only does
not, so merging other values is the likely cause.

## Where the gap is: calls that LLVM inlines

In `xsht check`, 800 million instructions behind LLVM, Forge calls
`AstArena::expr` (454 million) and `AstArena::stmt` (93 million) where LLVM has
them inlined at the hot calls. A trace of the inliner gives two causes:

- At O2 a function without a hint goes in up to a cost of 45, 67 in loops
  (`O2_THRESHOLD`). These two cost 99, and at O2 it does not count that the
  caller is recursive or runs in a loop.
- `partial_plan` puts the cheap side of a function's first branch in the caller
  and calls the function for the other side. Here the cheap side is only the
  panic of a bounds check, so the caller takes the check, makes the call all
  the same, and the function checks again.

Instructions against the same Forge, and the text of `xsh`:

| | suite | held out | `xsht check` | text |
| --- | ---: | ---: | ---: | ---: |
| a split only where the kept side returns | -0.2% | -0.3% | -3.9% | -0.6% |
| that, and a limit of 70 | -2.9% | -2.0% | -5.2% | +6.3% |
| a limit of 110 | -2.9% | -2.8% | -8.2% | +15.7% |
| LLVM | -9.2% | -9.5% | -15.9% | +17.0% |

The first row was timed as above, against main at `3947ef80`, and does not run
faster: 0.997 [0.990, 1.003] on `xsht check` (110 blocks), 1.001 [0.997, 1.006]
on the suite, and 1.005 [1.000, 1.009] on ripgrep, jaq and Gluon's Ninja at O2,
which all execute slightly fewer instructions with it. A check that never
fails costs next to nothing to repeat.

A higher limit is closed too. The bar, set before timing, was 2% less CPU time
on programs it was not tuned on. Main with only the limit changed, at O2, new
over old (52 blocks, two copies of main in each):

| | limit 70 | limit 110 | main against main |
| --- | ---: | ---: | ---: |
| CPU time, mean of the three | 0.985 [0.981, 0.990] | 0.989 [0.983, 0.995] | 1.001 [0.995, 1.007] |
| ripgrep, three searches | 0.996 [0.987, 1.004] | 0.985 [0.976, 0.994] | 1.001 |
| jaq, two filters | 0.964 [0.957, 0.972] | 0.972 [0.965, 0.979] | 0.996 |
| Gluon's Ninja, a dry run | 0.997 [0.986, 1.006] | 1.009 [0.996, 1.024] | 1.004 |
| text: ripgrep, jaq, Ninja | +4.6%, +5.5%, +2.5% | +11.1%, +13.2%, +7.6% | |
| `rustc -Copt-level=2` on `regex-syntax`, instructions | +4.6% | +7.8% | |

Only jaq passes the bar, by 3.6% for 5.5% more code; the others gain at most
1.5% and pay the same. Inlining more by one number is not the way to close the
gap. A rule that knows which copies pay (jaq's) would have to come first.

In `mime_batch` the `split_whitespace` search writes memory 192 million times
against LLVM's 66 million.

## Checked by hand

Ten loads of the hottest functions (none from the frontend), against the printed IR of the final
bodies (`decode_variant` is the closure of `ExprView::decode_row`):

| load | reason | what the IR shows |
| --- | --- | --- |
| `decode_row::{1b}::decode_variant` `v29`, `[v1+0]` | `late` | `v4` in the entry block has it; only `v2+16`, another `noalias` parameter, is written since |
| same, `v226`, `[v1+32]` | `late` | `v72` in a block that dominates it has it |
| same, `v212`, `[v2+24]` | `meets_above` | `v33` on one way and `v50` on the other, which meet in block16; both come from the same field, so this one becomes `late` or `same_value_above` once those two are gone |
| same, `v213`, `[v2+0]` | `late_moved` | `v73` has it on every path, and is `late_moved` itself: `cse` run once more takes both away, and loads the place in another block |
| same, `v262`, `[ss2+12]` | `one_path` | the upper half of a stored `i64` on two ways, filled by a call on the third |
| `decode_row::{c}::decode_variant` `v45`, `[v2+8]` | `one_path` | read on one side of the branch on `v2+24`, not on the other |
| `decode_row::{C}::decode_variant` `v123`, `[v1+0]` | `same_value_above` | `v4` in the entry block on every path; paths meet twice, with a store to `v2+16` on the way |
| `decode_row::{v}::decode_variant` `v96`, `[v2+24]` | `call` | `v8` in the entry block, then `borrow(.., v2)`, which may write it |
| `indexed_eager_atom_value` `v274`, `[ss2+8]` | `call` | `LoweredValue::clone(v271, ..)` fills `ss2`; the value behind it is an older one of the same slot, so there is nothing to forward |
| same, `v20`, `[v3+32]` | `part_known` | an `i64` load after an `i8` load of the same address |

Two reasons were wrong when this was first checked, and are right now:
`v73`, `[v2+0]`, and `v213` were `meets_above` and `limit`, though the pass takes
both away and makes a load elsewhere. That is why `late_moved` is a reason of its
own. Two things to know when reading the numbers: `call` counts places that
the call fills, and one kept load can be the reason of the next.
