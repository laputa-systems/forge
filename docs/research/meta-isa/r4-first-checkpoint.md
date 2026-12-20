# R4 first checkpoint: allocation and exact-copy contract evidence

Decision: **STOP the exact-copy contract; NARROW for allocation.** Most hot copies already have a
length the compiler knows ([call sites](#hot-memcpy-call-sites)), so a contract would tell it nothing
new. They reach libc because Forge inlines at most 128 bytes in a function that holds no 256-bit
values. The next experiment is that ordinary lowering limit. Keep the link-time provider
identity/contract check; do not start a general allocation contract or allocator replacement.

## Question and scope

Can a provider-bound allocation or exact-copy contract (R4) matter for a real fleet program before
anyone builds it? Measured target: release-shaped XSH built by Forge with Crabc's memory functions
(`crabc-forge`), on the seven `xsh-evaluator` development workloads in `research/meta-isa/harness.sh`
(`XSH_DEVELOPMENT`: `json_lines_batch fmt_batch quote_batch cli_repeated_parse text_pad_batch
checksum_batch mime_batch`).

Binary inspected (r0 artifact, read-only):

- `/home/josh/repos/laputa-systems/forge/.work/wt/meta-isa-r0/.work/x/crabc-forge/x86_64-unknown-linux-musl/dist/xsh`
- SHA-256 `3ae8bb40376e44a0e301c14137c307d71dfbe97962b7699388fc12d43e82bbef` (36,821,392 bytes)
- Built with XSH's `dist` profile (`research/meta-isa/harness.sh:255-266`): `lto = "fat"`,
  `codegen-units = 1`, `opt-level = 2` (inherited from `release`, `Cargo.toml:198-221`),
  `-Ctarget-cpu=x86-64-v3`, `-Cpanic=immediate-abort`, `-Zlocation-detail=none`, and Crabc's
  `memcpy/memmove/memset/memcmp` members pre-linked ahead of musl. The frontend `xsht check` suite is
  not measured: r0's `build_crabc` builds only `xsh` with Crabc memory functions
  (`harness.sh:260-261,165-171`), and stock-musl `xsht` is a different provider. XSH source paths
  cited below are relative to `$R0/src/xsh`.

## Exact commands and method

All scratch paths below are relative to the worktree unless prefixed with `$R0`. Set:

```sh
R0=/home/josh/repos/laputa-systems/forge/.work/wt/meta-isa-r0/.work
B=$R0/x/crabc-forge/x86_64-unknown-linux-musl/dist/xsh
GLOB=/home/josh/repos/laputa-systems/forge/.work/wt/meta-isa-crabc
TMP=$GLOB/.work/tmp
cd "$R0/src/xsh/bench/stdlib-port"
```

Canonical environment: `XSH_PREPARED_CACHE=off` (mandatory; without it the prepared-cache path
changes dynamic counts drastically), and the five variables effective under `perf`:
`PATH=/usr/libexec/perf-core:/usr/bin:/bin`, `XSH_PREPARED_CACHE=off`, `DEBUGINFOD_URLS=`,
`PREFIX=/usr`, `PERF_BUILDID_DIR=.debug`. XSH parses its environment at startup, so the environment
must be fixed for counts; `env -i PATH=/usr/bin:/bin XSH_PREPARED_CACHE=off DEBUGINFOD_URLS=` lets
`perf` supply the remaining values, and `method/measure.gdb` sets the same five explicitly. PIE load
base under `setarch x86_64 -R` is `0x7ffff5c00000` for all runs.

Dynamic allocator/copy counts, requested/block bytes, request/block size bins and allocator class
histogram (gdb Python breakpoints at entry symbols, argument registers, and `DIRECT` page records):

```sh
for w in json_lines_batch fmt_batch quote_batch cli_repeated_parse text_pad_batch checksum_batch mime_batch; do
  nice -n 15 sh "$GLOB/research/meta-isa/crabc/method/counts.sh" "$B" "$w.xsh" "$TMP/m-$w.tsv"
done
```

`method/counts.sh` reads `method/syms-forge.txt` (addresses for this pinned binary) and runs
`setarch x86_64 -R gdb -q -batch -x method/measure.gdb --args "$B" "$w.xsh"`. Breakpoints cover
`memcpy`, `memmove`, `memset`, `memcmp`, `__memcpy_fwd`, libc `malloc/free/realloc/calloc`, Rust
`__rust_alloc/__rust_realloc/__rust_alloc_zeroed`, and allocator `mi_malloc`, `mi_malloc_aligned`,
`mi_zalloc`, `mi_zalloc_aligned`, `mi_free`, `mi_realloc`, `mi_realloc_aligned`. Page record offsets
come from `crates/xsh-allocator/page.rs:18-45` (`size == 64`; `+0x0` thread, `+0x8` bitmap, `+0x10`
slice, `+0x14` reciprocal, `+0x18` list, `+0x19` class, `+0x1a` slices/back-link), `map.rs:29-44,58-60`
(`DIRECT` index `(address >> 16) % (1024 * 64)`, 64-byte records) and `class.rs:9-19,60-84`
(39 slab classes 8..16384 B, 3 run classes, huge class 42). Class-row sums equal entry call totals
exactly (e.g. `quote_batch`: `mi_malloc` 18,905, `mi_free` 7,555).

Retired instructions (`instructions:u`, user space, exact hardware count):

```sh
for w in json_lines_batch fmt_batch quote_batch cli_repeated_parse text_pad_batch checksum_batch mime_batch; do
  env -i PATH=/usr/bin:/bin XSH_PREPARED_CACHE=off DEBUGINFOD_URLS= \
    setarch x86_64 -R perf stat -x, -o "$TMP/ins.csv" -e instructions:u -- "$B" "$w.xsh" >/dev/null
  awk -F, '$1 ~ /^[0-9]+$/ {print $1}' "$TMP/ins.csv"
done
```

Instruction attribution by symbol/callee, period-weighted:

```sh
sh "$GLOB/research/meta-isa/crabc/method/ranges.sh" "$B" > "$TMP/ranges-forge.tsv"
for w in json_lines_batch fmt_batch quote_batch cli_repeated_parse text_pad_batch checksum_batch mime_batch; do
  nice -n 15 sh "$GLOB/research/meta-isa/crabc/method/instrruns.sh" \
    "$B" "$w" "$TMP/ranges-forge.tsv" "$TMP" 20000 120
done
```

`method/ranges.sh` emits runtime address ranges for every text symbol matching `xsh_allocator`,
`___rust_alloc*`, `___rust_realloc*`, `___rust_dealloc*` (all `xsh_allocator::*` entries and
callees, including monomorphized iterator/closure helpers) plus `memcpy`, `memmove`, `memset`,
`__memcpy_fwd` (copy/fill, leaf functions with no calls; `memmove` tail-jumps to `__memcpy_fwd`) and
`memcmp` (separate, not a copy/fill contract family). `method/instrruns.sh` runs
`perf record -q -e instructions:u -F 99999` repeatedly until about 20,000 samples per workload,
concatenates `perf script -F period,ip`, classifies each sample IP, and divides summed sample
periods by total summed periods. Each workload's summed periods covered 94.5%-98.7% of the
`perf stat` retired-instruction count (start/end sampling gaps); total exact instructions are from
`perf stat`. Allocator category includes `xsh_allocator` code and the `__rust_alloc` /
`__rust_realloc` / `__rust_alloc_zeroed` shims; copy/fill includes its `memcpy`/`memmove`/`memset`
callees. `perf record` periods and symbol ranges agree with `perf report` (one `mime_batch` run:
classified allocator 22.5434% vs `perf report` 22.54%).

Cross-check: independent `perf stat -e mem:<addr>:x` hardware breakpoints (4 events per run,
`Lost Samples: 0`) agreed with gdb on clean-env counts (`quote_batch`: `mi_free` 7555, `memcpy`
4738, `memmove` 1240, `memset` 212, `memcmp` 15929, `mi_malloc` 18905, `mi_realloc` 2013). Full
inherited shell environment with `XSH_PREPARED_CACHE=off` gives larger startup counts (`quote_batch`:
`mi_free` 8028 vs 7555, `mi_malloc` 19378 vs 18905, `memcpy` 5053 vs 4738, `memmove` 1301 vs 1240,
`memset` 206 vs 212, `memcmp` 16110 vs 15929) because XSH parses environment strings; the r0
harness inherits the shell environment, so absolute counts there differ modestly (about +6% deallocs
on the shortest workload). All tables below use the fixed canonical environment.

Fixture check:

```sh
cd "$GLOB" && sh research/meta-isa/crabc/check.sh
```

## Dynamic allocator calls and bytes

Requested bytes are argument sums; block bytes are allocator-returned block sizes read from page
classes. `mi_zalloc` is zeroed allocation. `mi_malloc_aligned`, `mi_zalloc_aligned` and
`mi_realloc_aligned` had 0 dynamic entries in all seven workloads. `rust_alloc` (18,877 in
`quote_batch`), `rust_realloc` and `rust_alloc_zeroed` are Rust shims that tail-jump into the
`mi_*` entries; they are **not additive** with `mi_*`. `libc_malloc`/`libc_free`/`libc_realloc`
were 6/3/1 per workload (startup only) and are excluded.

| workload | `mi_malloc` calls / req B / block B | `mi_zalloc` calls / req B / block B | `mi_realloc` calls / req B / block B | `mi_free` calls / freed block B |
|---|---:|---:|---:|---:|
| json_lines_batch | 189,363 / 12,172,555 / 13,323,424 | 55 / 67,291 / 67,736 | 1,173 / 2,670,071 / 2,725,120 | 177,461 / 13,067,872 |
| fmt_batch | 46,647 / 4,643,645 / 4,831,544 | 29 / 66,594 / 66,792 | 992 / 350,894 / 360,200 | 35,298 / 3,527,840 |
| quote_batch | 18,905 / 2,318,623 / 2,497,424 | 28 / 66,679 / 66,816 | 2,013 / 485,710 / 499,000 | 7,555 / 1,258,632 |
| cli_repeated_parse | 39,077 / 3,493,681 / 3,795,600 | 28 / 68,047 / 68,168 | 1,471 / 943,620 / 954,280 | 27,715 / 2,789,664 |
| text_pad_batch | 43,759 / 4,525,616 / 4,791,776 | 28 / 66,832 / 66,984 | 3,119 / 679,354 / 721,960 | 32,407 / 3,654,232 |
| checksum_batch | 22,735 / 2,744,438 / 2,969,352 | 26 / 66,760 / 66,912 | 995 / 350,683 / 359,904 | 11,382 / 1,665,432 |
| mime_batch | 195,963 / 11,064,725 / 12,314,280 | 29 / 67,287 / 67,536 | 1,035 / 386,526 / 396,616 | 184,609 / 11,029,136 |

Notes: `mi_malloc` includes allocations from Rust `__rust_alloc` plus internal shrink-path
allocations from `GlobalAlloc::realloc` (`crates/xsh-allocator/global.rs:30-48`; e.g. `quote_batch`
`mi_malloc` 18,905 vs `rust_alloc` 18,877, `mi_realloc` 2,013 vs `rust_realloc` 2,039). `mi_free`
includes explicit deallocs plus those internal shrink-path frees. `mi_zalloc` counts equal
`rust_alloc_zeroed` counts exactly.

## Copy/fill calls, bytes and sizes

`memcmp` is not in the R4 exact-memory copy/fill family (copy/fill extent); it is shown separately
and excluded from the ceiling below.

| workload | `memcpy` calls / bytes | `memmove` calls / bytes | `memset` calls / bytes | `memcmp` calls / bytes (not eligible) |
|---|---:|---:|---:|---:|
| json_lines_batch | 74,724 / 13,210,968 | 1,447 / 124,732 | 450 / 20,974 | 22,159 / 160,244 |
| fmt_batch | 71,041 / 13,265,617 | 1,240 / 113,268 | 6,894 / 346,039 | 15,172 / 111,891 |
| quote_batch | 4,738 / 977,459 | 1,240 / 113,252 | 212 / 13,961 | 15,929 / 112,687 |
| cli_repeated_parse | 4,742 / 1,308,630 | 1,340 / 113,848 | 265 / 18,122 | 29,902 / 185,813 |
| text_pad_batch | 30,518 / 4,356,867 | 1,241 / 113,332 | 235 / 14,497 | 15,619 / 112,324 |
| checksum_batch | 10,572 / 1,822,889 | 1,240 / 113,280 | 225 / 13,876 | 16,744 / 115,396 |
| mime_batch | 41,735 / 3,560,062 | 1,245 / 113,380 | 4,236 / 139,979 | 23,638 / 144,512 |

Mean bytes per call are small: `memcpy` 85 B (`mime_batch`) to 276 B (`cli_repeated_parse`);
`memmove` 85-91 B; `memset` 33-68 B; `memcmp` 6-7 B. `memcpy` call-size distribution (counts):

| size bin | json | fmt | quote | cli | text_pad | checksum | mime |
|---|---:|---:|---:|---:|---:|---:|---:|
| 0-16 B | 1,013 | 504 | 1,112 | 570 | 513 | 1,003 | 19,050 |
| 17-32 B | 606 | 395 | 401 | 466 | 6,013 | 907 | 6,408 |
| 33-64 B | 10,407 | 327 | 333 | 338 | 1,030 | 1,330 | 331 |
| 65-128 B | 381 | 301 | 302 | 390 | 999 | 296 | 1,300 |
| 129-256 B | 61,214 | 57,061 | 2,073 | 1,857 | 20,672 | 5,565 | 13,085 |
| 257-1024 B | 891 | 12,325 | 381 | 906 | 1,152 | 1,343 | 1,430 |
| >1024 B | 212 | 128 | 136 | 215 | 139 | 128 | 131 |

`memmove` calls are almost constant across workloads (~1,240 calls, ~113 KB), mostly 17-256 B
bins; `memset` is concentrated in 17-32 B (and 129-256 B in `fmt_batch`; 17-32/33-64 B in
`mime_batch`).

## Allocator size classes

Allocation request size classes (sum of `mi_malloc` + `mi_zalloc` + `mi_realloc` by new requested
size; `0` calls in every workload):

| request bin | json | fmt | quote | cli | text_pad | checksum | mime |
|---|---:|---:|---:|---:|---:|---:|---:|
| 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 1-8 | 22,811 | 5,913 | 3,929 | 9,028 | 2,636 | 1,905 | 94,964 |
| 9-16 | 2,671 | 1,973 | 2,994 | 4,988 | 3,408 | 2,494 | 20,522 |
| 17-32 | 65,830 | 12,707 | 6,283 | 15,469 | 10,559 | 8,241 | 29,801 |
| 33-64 | 71,717 | 1,291 | 1,515 | 3,401 | 9,042 | 3,307 | 13,839 |
| 65-128 | 12,701 | 22,222 | 2,235 | 2,834 | 15,540 | 3,726 | 30,238 |
| 129-256 | 11,583 | 1,324 | 1,726 | 1,720 | 2,731 | 1,321 | 1,350 |
| 257-512 | 1,993 | 1,479 | 1,490 | 1,706 | 2,214 | 1,489 | 2,511 |
| 513-1024 | 999 | 603 | 606 | 846 | 609 | 1,106 | 1,621 |
| 1025-2048 | 167 | 75 | 77 | 331 | 80 | 86 | 1,094 |
| 2049-4096 | 52 | 39 | 40 | 167 | 40 | 39 | 1,042 |
| 4097-8192 | 27 | 20 | 21 | 62 | 21 | 20 | 21 |
| 8193-16384 | 15 | 11 | 14 | 13 | 12 | 11 | 13 |
| 16385-65536 | 17 | 11 | 16 | 11 | 13 | 11 | 11 |
| 65537-262144 | 4 | 0 | 0 | 0 | 1 | 0 | 0 |
| 262145-524288 | 3 | 0 | 0 | 0 | 0 | 0 | 0 |
| >524288 | 1 | 0 | 0 | 0 | 0 | 0 | 0 |

Deallocation block size classes (`mi_free` freed block sizes):

| block bin | json | fmt | quote | cli | text_pad | checksum | mime |
|---|---:|---:|---:|---:|---:|---:|---:|
| 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 1-8 | 21,076 | 4,204 | 1,217 | 7,232 | 919 | 193 | 93,244 |
| 9-16 | 1,282 | 608 | 1,626 | 3,609 | 2,039 | 1,127 | 19,148 |
| 17-32 | 61,540 | 8,632 | 2,205 | 11,378 | 4,382 | 4,165 | 25,723 |
| 33-64 | 70,909 | 518 | 740 | 2,618 | 8,268 | 2,534 | 13,063 |
| 65-128 | 10,720 | 20,409 | 422 | 1,013 | 13,726 | 1,915 | 28,423 |
| 129-256 | 10,601 | 355 | 756 | 656 | 1,761 | 352 | 373 |
| 257-512 | 577 | 319 | 327 | 453 | 1,050 | 329 | 1,344 |
| 513-1024 | 555 | 163 | 165 | 322 | 167 | 666 | 1,179 |
| 1025-2048 | 132 | 42 | 43 | 216 | 46 | 53 | 1,060 |
| 2049-4096 | 32 | 22 | 22 | 149 | 22 | 22 | 1,024 |
| 4097-8192 | 16 | 12 | 12 | 53 | 12 | 12 | 12 |
| 8193-16384 | 9 | 7 | 9 | 9 | 7 | 7 | 9 |
| 16385-65536 | 9 | 7 | 11 | 7 | 7 | 7 | 7 |
| 65537-262144 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |
| 262145-524288 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| >524288 | 1 | 0 | 0 | 0 | 0 | 0 | 0 |

`mi_zalloc` calls are 26-55 per workload (1-8 B, 9-16 B, 17-32 B and one 16 KiB-64 KiB call);
`mi_realloc` new sizes are dominated by 9-16 B, 1-8 B, 17-32 B and 129-256 B bins, with
`text_pad_batch` adding 2,141 reallocs in 33-64 B and `cli_repeated_parse`/`mime_batch` having
notable 1025-4096 B tails.

## Retired instructions in allocator and copy/fill work

Exact instructions from `perf stat`; category shares are period-weighted sample shares (about
20,000 samples per workload, 12-77 repeated runs, coverage 94.5%-98.7%). "Ceiling" is allocator +
copy/fill, i.e. the largest possible retired-instruction saving if **every** measured allocator
entry/callee and every copy/fill call became free. `memcmp` is listed outside the contract ceiling.

| workload | instructions:u | samples (runs) | allocator % | copy/fill % | alloc+copy ceiling % | ceiling est. instr | memcmp % |
|---|---:|---:|---:|---:|---:|---:|---:|
| json_lines_batch | 239,144,253 | 21,488 (12) | 2.60 | 2.48 | 5.08 | 12,154,507 | 0.25 |
| fmt_batch | 66,286,768 | 20,386 (31) | 2.43 | 8.52 | 10.95 | 7,257,009 | 0.65 |
| quote_batch | 11,407,706 | 20,212 (77) | 12.35 | 2.25 | 14.60 | 1,665,719 | 4.23 |
| cli_repeated_parse | 19,516,526 | 20,147 (58) | 11.80 | 1.52 | 13.32 | 2,599,348 | 3.54 |
| text_pad_batch | 42,658,144 | 20,061 (40) | 5.32 | 4.89 | 10.21 | 4,355,183 | 1.03 |
| checksum_batch | 17,899,437 | 20,062 (66) | 9.43 | 3.96 | 13.39 | 2,396,144 | 2.80 |
| mime_batch | 61,804,498 | 20,003 (35) | 18.08 | 2.77 | 20.84 | 12,883,024 | 0.80 |

Sample counts support the workload ordering; `json_lines_batch`'s 5.08% ceiling is marginal at
this sample size (~1,354 allocator+copy samples of 21,488 total; periods are weighted, so this is
not a confidence interval).

Where the allocator instructions sit (share of total retired instructions, largest symbols):

- `mime_batch` (allocator 18.08%): `mi_free` 7.98%, `mi_malloc` 7.73%, `block::allocate_again`
  1.00%, `__rust_alloc` 0.46%, `slab::refill` 0.27%; fast paths are ~15.7 points of the 18.08.
- `quote_batch` (12.35%): `mi_malloc` 4.23%, `block::relocate` 1.82%, `mi_free` 1.64%,
  `slab::refill` 1.27%, `block::allocate_again` 0.61%, `block::allocate_slowly` 0.49%,
  `__rust_alloc` 0.40%, `mi_realloc` 0.29%, `shard::create_page` 0.27%; about half is heap
  maintenance/refill/slow paths.
- `fmt_batch` (allocator 2.43%, copy 8.52%): `mi_malloc` 1.18%, `mi_free` 0.27%,
  `block::relocate` 0.19%, `slab::refill` 0.19%, `memcpy` 8.24% dominates the contract-relevant
  ceiling.
- Copy shares by routine are dominated by `memcpy` (e.g. 8.24% in `fmt_batch`, 2.63% in
  `mime_batch`, 1.65% in `quote_batch`); `memmove` and `memset` are each below ~0.55% except
  `fmt_batch` `memset` ~0.15%.

## Comparison with G4 and the contract-eligible bound

G4 requires at least one material real-consumer win attributable specifically to the contract:
`>=5%` on a representative workload, **or** `>=10%` fewer dynamic allocation/copy operations with
a meaningful end-to-end effect. The all-memory-free ceiling clears 5% of retired instructions on
six of seven workloads (5.08%-20.84%) and is marginal on `json_lines_batch` (5.08%). If `memcmp`
were included, the share would be 5.33%-21.64%, but `memcmp` is not a copy/fill contract and its
instruction share does not make an allocation/copy contract eligible. This ceiling is an upper
bound on **total** allocator + copy/fill instructions, not on contract-attributable instructions:
a contract cannot delete the need to allocate memory, cannot remove bitmap/free-list maintenance
for live allocations, and cannot delete a runtime-sized copy whose bytes are still needed. In
`fmt_batch` and `json_lines_batch`, ~80% of `memcpy` calls are in the 129-256 B bin, and most of
those have a constant length ([call sites](#hot-memcpy-call-sites)); the 0-16 B class where `small_copy`/constant inlining already applies is a
minority of calls. In `mime_batch` 15.7 of the 18.08 allocator points are `mi_malloc`/`mi_free`
fast paths.

Dynamic operation counts (allocator entries = `mi_malloc` + `mi_zalloc` + `mi_realloc`; copy/fill
= `memcpy` + `memmove` + `memset`; total includes `mi_free`):

| workload | allocator calls | `mi_free` | copy/fill calls | total alloc/free/copy ops | copy share | allocator calls share |
|---|---:|---:|---:|---:|---:|---:|
| json_lines_batch | 190,591 | 177,461 | 76,621 | 444,673 | 17.2% | 42.9% |
| fmt_batch | 47,668 | 35,298 | 79,175 | 162,141 | 48.8% | 29.4% |
| quote_batch | 20,946 | 7,555 | 6,190 | 34,691 | 17.8% | 60.4% |
| cli_repeated_parse | 40,576 | 27,715 | 6,347 | 74,638 | 8.5% | 54.4% |
| text_pad_batch | 46,906 | 32,407 | 31,994 | 111,307 | 28.7% | 42.1% |
| checksum_batch | 23,756 | 11,382 | 12,037 | 47,175 | 25.5% | 50.4% |
| mime_batch | 197,027 | 184,609 | 47,216 | 428,852 | 11.0% | 45.9% |

So the `>=10% fewer dynamic allocation/copy operations` branch has nominal headroom on six of
seven workloads for copy/fill alone and on all for allocator calls, but "with a meaningful
end-to-end effect" is not established: eliminating 10% of copy calls would remove roughly 0.2-0.9
percentage points of instructions, and eliminating allocations needs a lifetime/nonescape proof
(not the first allocation fixture) or fixed-layout specialization; the contract-eligible subset
was not measured and is reported missing rather than estimated.

## What ordinary LTO, inlining and existing Rust/LLVM allocator attributes already remove

- The measured binary is `dist` profile: fat LTO, one codegen unit, `opt-level = 2`, x86-64-v3,
  immediate-abort (`Cargo.toml:198-221`, `harness.sh:255-266`). Ordinary whole-program LTO is
  already on in every number above.
- `xsh-allocator` intentionally marks its C-API entry points `#[inline(never)]` because "LTO would
  copy the fast paths into their callers, which adds megabytes"
  (`crates/xsh-allocator/capi.rs:2,96-118,145-210`). Thus LTO does **not** inline `mi_malloc`/
  `mi_free`/`mi_realloc`; call overhead and the shared fast path body remain by design. The
  `GlobalAlloc` methods are `#[inline]` and `mi_malloc_auto_align`/`mi_zalloc_auto_align` are
  `#[inline(always)]` (`crates/xsh-allocator/global.rs:12-48`, `capi.rs:44-64`), so the Rust
  shim already inlines the alignment dispatch: `__rust_alloc` is only 28 bytes and tail-jumps to
  `mi_malloc`/`mi_malloc_aligned`, and `__rust_realloc` is 433 bytes and inlines the
  `GlobalAlloc::realloc` shrink logic; their measured shares are small (`__rust_alloc` 0.40% in
  `quote_batch`, 0.46% in `mime_batch`, 0.10% in `fmt_batch`; `__rust_realloc` 0.18% in
  `quote_batch`).
- Forge's default-allocator direct redirect (`crates/rustc_codegen_forge/src/driver.rs:447-467`)
  applies only when `allocator_kind_for_codegen == Default`; XSH links a custom `#[global_allocator]`,
  so that redirect does not apply here.
- Copy routines: constant-size copies are lowered inline up to eight vector moves, and `small_copy`
  covers copies up to 16 bytes (`docs/research/meta-isa/r0-census.md:88-89,117-119`). Eight moves are
  128 bytes unless the function already holds `ymm` values (`copy_chunk` in
  `crates/forge-x86_64/src/emit.rs`), so longer constant copies do appear in the dynamic counts above.
- Rust/LLVM allocator attributes (`GlobalAlloc` contract, allocator shims, dead-allocation/forwarding
  opportunities, `noalias`/`allocsize`-style knowledge) are already active in this optimized build.
  An ablation build (e.g. `method/measure` with `FORGE_NO_ALLOC_REDIRECT`/
  `FORGE_NO_ALLOC_FAST_PATH` or LLVM attributes disabled, or a non-LTO/non-inline build) was not
  run, so the **amount removed by those mechanisms compared with unoptimized source is missing**;
  only the residual dynamic counts and instruction shares after them are measured.

## Provider identity and copy-extent fixture

Directory `research/meta-isa/crabc/` (4 files, **259 lines**; no framework, no dependency beyond
POSIX `sh` and the existing C toolchain/binutils):

- `provider.c` (31 lines): static provider exporting `provider_copy(dst, src)` copying
  `PROVIDER_EXTENT` bytes (default 16), plus a `.provider.contract` section containing
  `provider=copy`, `version=crabc.copy.v1`, `copy_extent=16`; compile-time macros let negative
  controls alter version, extent, or bytes.
- `consumer.c` (37 lines): assumes a 16-byte copy, uses 8-byte guards before and after, verifies
  copied bytes and untouched guards, and prints a positive verification line.
- `link.sh` (104 lines): the link-time check. It rejects missing manifest/provider/consumer,
  parses the fixed manifest lines (`provider`, `version`, `copy_extent`, `provider_sha256`), checks
  version is `crabc.copy.v1`, extent is numeric and exactly 16 (the consumer's exact extent), compares the manifest
  SHA-256 with the exact `provider.o` bytes, extracts `.provider.contract` with `objcopy` and
  requires exactly three lines whose provider/version/extent match the manifest. Only then does it
  invoke `cc` to link consumer and provider. It fails closed on any mismatch and produces no output
  executable.
- `check.sh` (87 lines): compiles provider/consumer, generates a manifest bound to the positive
  provider object's SHA-256, runs the positive link and executes it, then asserts all six negative
  controls fail and leave no output: (1) substituted provider bytes with identical metadata but a
  different hash, (2) edited manifest fact (`copy_extent=24`) with unchanged provider hash,
  (3) version mismatch (`provider` v2 with manifest hash updated to it, manifest v1), (4) missing
  manifest, (5) provider violating stated extent (`PROVIDER_EXTENT=8` that declares and copies 8
  bytes, with manifest hash updated to it and manifest extent 16), (6) oversized provider
  (`PROVIDER_EXTENT=24` with a matching 24-byte manifest, which an extent check of `>= 16` accepted
  before 2026-12-20 even though the consumer relies on exactly 16).

Exact command and observed result (`exit 0`):

```text
$ sh research/meta-isa/crabc/check.sh
POSITIVE accepted: positive: provider copy extent 16 verified
REJECTED substituted-provider: link check failed: provider bytes do not match manifest sha256: ...
REJECTED edited-manifest: link check failed: manifest copy_extent 24 is not the consumer's exact extent 16
REJECTED version-mismatch: link check failed: provider version mismatch: 'crabc.copy.v2' != 'crabc.copy.v1'
REJECTED missing-manifest: link check failed: manifest missing: .../no-such-manifest
REJECTED extent-violation: link check failed: provider copy_extent mismatch: '8' != '16'
REJECTED oversized-extent: link check failed: manifest copy_extent 24 is not the consumer's exact extent 16
ALL 6 NEGATIVE CONTROLS REJECTED
```

Methodology helpers (not part of the fixture) are in `research/meta-isa/crabc/method/` (6 files,
382 lines): `measure.gdb` (303), `ranges.sh` (22), `instrruns.sh` (30), `counts.sh` (11),
`classify.awk` (15), `syms-forge.txt` (1).

Fixture limits: the link check proves manifest-vs-provider **identity and declared metadata**
binding, not semantic truth of the machine code (`docs/meta-isa-research.md:138`: link evidence
establishes implementation identity, not semantics). A provider that embeds `copy_extent=16` but
copies 8 bytes would pass this check if its hash matched the manifest; the positive runtime check
would catch that only when executed. The manifest is generated per build in the fixture rather than
persisted as a checked-in receipt, the provider is synthetic C rather than the real Crabc memory
objects or a Rust/XSH codegen hook, and there is no compiler contract consumption or performance
measurement in the fixture. It does not test cross-compilation or a real linker plugin; `link.sh`
wraps the link step.

## Recommendation: NARROW

1. **NARROW (bounded proof/identity track):** keep the link-time identity + manifest + extent
   fixture as the accepted mechanism; it is small, fails closed, and rejects all six
   negative controls.
2. **Do not GO on a general allocation contract or allocator replacement:** the allocator/copy
   ceiling is 5.08%-20.84% of retired instructions, but most of it is `mi_malloc`/`mi_free` fast
   paths (up to 15.7 points in `mime_batch`) and copies whose length the compiler already knows (up to
   8.52 points in `fmt_batch`), not facts a provider binding can erase. The contract-eligible subset and the
   amount already removed by LLVM/Rust allocator attributes are missing, so a material G4 win is
   not demonstrated.
3. **Next bounded experiment, ordinary lowering:** let a constant copy of 129 to 256 bytes use 32-byte
   moves wherever the target has AVX, and separately try 312 bytes. Compare XSH's retired instructions
   and text size on the seven workloads. Count the `vzeroupper` cost. Keep it only if a workload
   retires fewer instructions without a size increase that outweighs it.
4. **Still open for allocation:** no fixed-layout allocation site was inspected. Do not replace the
   allocator or broaden the contract schema without one.

## Hot memcpy call sites

`method/sites.gdb` breaks on `memcpy` in the pinned binary and counts calls by return address and
length. Its totals equal the counts above exactly.

```sh
env -i PATH=/usr/bin:/bin setarch x86_64 -R gdb -q -batch \
  -x "$GLOB/research/meta-isa/crabc/method/sites.gdb" --args "$B" fmt_batch.xsh
```

| workload | `memcpy` calls | from sites that only ever pass one length | disassembled, length is an immediate |
|---|---:|---:|---:|
| fmt_batch | 71,041 | 69,350 (97.6%) | 68,005 (95.7%) |
| json_lines_batch | 74,724 | 62,188 (83.2%) | 60,017 (80.3%) |

The last column covers the seven hottest `fmt_batch` sites and the four hottest `json_lines_batch`
sites. Lengths are 152 and 168 bytes in XSH's interpreter (`ExplicitFrames`), 232 bytes in its
serializer, and 312 bytes for 12,000 of the `fmt_batch` calls. The largest runtime-sized site is
`deser_core::io::write_output`, 10,000 calls of 40 to 46 bytes in `json_lines_batch`. The other five
workloads were not broken down by site.

## Missing and unverified

- Contract-eligible fraction of allocator/copy instructions and operations: **missing** (not
  estimated).
- Ablation deltas for ordinary LTO/inlining/Rust/LLVM allocator attributes relative to a
  non-LTO/non-inlined build: **missing** (no alternate XSH build was made; r0 artifacts reused).
- Frontend `xsht check` allocation/copy counts and instructions: **missing** (r0 `crabc-forge`
  does not contain `xsht`; stock-musl `xsht` is a different provider).
- Full inherited-env harness counts differ from canonical-env counts on startup (~6% deallocs on
  `quote_batch`); all tables use the fixed canonical env.
- Instruction shares are sampled (about 20,000 samples/workload), not exact per-symbol counters;
  all totals/instructions:u counts are exact. `json_lines_batch`'s 5.08% ceiling is near the 5%
  bar and has the largest relative sampling uncertainty.
- The fixture's link check is identity/metadata only; semantic copy-extent proof remains to be
  established by refinement/differential tests on the actual provider.
