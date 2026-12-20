# R4 allocation sites: LLVM vs Forge, classification, and verdicts

## Answer

**LLVM eliminates zero allocations relative to Forge on the same XSH source.**
For all three workloads the `mi_malloc + mi_zalloc + mi_realloc` totals are
identical, `mi_free` counts are identical, and request-byte totals differ by
only 2 B (same three allocations move between `mi_malloc` and `mi_zalloc`).
There is therefore **no class (a) evidence**: allocation elimination is not a
compiler capability that Forge lacks on these workloads.

The repeated-allocation lever is **ordinary XSH source code (class b)**:

- `mime_batch`: 181,108 of 197,027 allocations (91.9%) are repeated, and
  essentially all of them (181,010) are accounted for by ordinary source
  fixes, dominated by rebuilding the static builtin mime table on every
  `mime_table()` call (`insert_entry` 94,000 + `String::clone` 64,508).
- `cli_repeated_parse`: 24,110 of 40,576 allocations (59.4%) are repeated;
  the largest repeated sites are argv-list cloning and CLI option/name/value
  allocation (`<str as Display>::fmt` via `lowered_str_list_runtime_arg`,
  `push_positional_value`, `set_option_value`, `parse_scalar_word`,
  `parse_short_options`, `String::clone`, `Arc<str>::from`).
- `quote_batch`: 15,790 of 20,946 allocations (75.4%) are one-time
  initialization; the 5,156 repeated allocations are dominated by
  `shlex::quote_word` (2,000), `lowered_str_list_arg` (1,002), and
  `indexed_eager_atom_value` (1,001).

**Verdicts per class**

| class | verdict | evidence |
|---|---|---|
| (a) compiler capability Forge lacks | **STOP** | LLVM/Forge allocation and free totals match exactly on all three workloads; LLVM removes no allocation. |
| (b) ordinary XSH source change | **GO** | Repeated source-level sites dominate: `mime_batch` ~158.5k allocations from per-lookup builtin-table rebuild alone; `cli_repeated_parse` ~18k allocations from argv/option churn; `quote_batch` ~4k repeated allocations. All are fixable in XSH Rust without new compiler capability. |
| (c) needs information neither compiler has | **STOP** | The only candidate is `/etc/mime.types` host-overlay observation in `mime_table()` (`src/modules/mime.rs:43-52,81-99`). `/etc/mime.types` does not exist on this host, so **zero measured class (c) allocations** exist. Caching the builtin table is class (b) and still permits reading the host overlay on every lookup. |
| (d) not removable | **STOP** | Final owned return values/list storage and one-time persistent ApiSpec/registry structures cannot be deleted without changing ownership/data representation; no repeated-loop lever remains there. |

**MetaISA allocation-contract / separate-layer verdict: STOP.** There is no
class (a) gap and no measured class (c) site with headroom. The evidence does
not justify semantic-contract machinery or preserving MetaISA as a separate
layer. Pursue the class (b) XSH source changes instead.

---

## Scope and pinned inputs

All measurements are read-only on pinned binaries; no compiler or XSH source
was edited and no pinned binary was overwritten. Worktree base:
`d840bbb87f42fab4852773eee9c544f01e5ea72b`.

| input | identity |
|---|---|
| XSH source | `/home/josh/repos/laputa-systems/forge/.work/wt/meta-isa-r0/.work/src/xsh` at `bd94e6f0365b196f1c9c794d255b0f2cdd250e51` |
| Forge binary | `.../meta-isa-r0/.work/x/crabc-forge/x86_64-unknown-linux-musl/dist/xsh` |
| Forge SHA-256 / size | `3ae8bb40376e44a0e301c14137c307d71dfbe97962b7699388fc12d43e82bbef` / 36,821,392 B |
| LLVM binary | `.../meta-isa-r0/.work/x/crabc-llvm/x86_64-unknown-linux-musl/dist/xsh` |
| LLVM SHA-256 / size | `056557f1c2e6206d7bfb01ba91923e251c42767e906fc2da7c115214876dce66` / 36,734,776 B |
| Workloads | `src/xsh/bench/stdlib-port/{mime_batch,quote_batch,cli_repeated_parse}.xsh` |

Both binaries are static PIE x86-64 with symbols but no source line tables
(`Cargo.toml` release profile has `debug = 0`, `strip = "debuginfo"`). With
`setarch x86_64 -R` the PIE load base is fixed at `0x7ffff5c00000`, so
PIE-relative return addresses symbolize identically across runs. Host:
AMD Ryzen 9 9950X, 32 CPUs, 60 GiB RAM, kernel/perf 7.3.9,
`perf_event_paranoid=2`.

Canonical environment for counts and instructions: `env -i PATH=/usr/bin:/bin
XSH_PREPARED_CACHE=off DEBUGINFOD_URLS=` with `setarch x86_64 -R`; gdb scripts
set the five variables used by the earlier method (`PATH=/usr/libexec/perf-core:/usr/bin:/bin`,
`XSH_PREPARED_CACHE=off`, `DEBUGINFOD_URLS=`, `PREFIX=/usr`,
`PERF_BUILDID_DIR=.debug`). All commands were run under `nice -n 15`.

### Workload shape

- `mime_batch.xsh`: 500 rounds of `mime.lookup_ext("tar.gz")` and
  `mime.lookup_path(p"build/out.json")`, summing `mime.byte_len()`
  = 1,000 `mime` module calls (`lookup_ext` directly 500 times and once per
  suffix inside `lookup_path` 500 times; `path_extensions("build/out.json")`
  yields one suffix `json`).
- `quote_batch.xsh`: 200 rounds appending five string literals to `words`,
  then one `shlex.join(words).byte_len()` over 1,000 words.
- `cli_repeated_parse.xsh`: 40 rounds extending `operand` with three strings
  (40 files, 40 `-I`, 40 includes = 120 argv entries), then 40 parses of the
  same 120-entry list with repeated short option `include`/`I` and repeated
  positional `files`.

---

## Reproducing the measurements

Helpers live in `research/meta-isa/crabc/method/`:

- `syms.sh` resolves per-binary `MEASURE_SYMS` runtime addresses. Its Forge
  output is byte-identical to the checked-in `syms-forge.txt`;
  `syms-llvm.txt` records the LLVM resolutions.
- `alloc-sites.gdb` breaks on `mi_malloc`, `mi_zalloc`, `mi_malloc_aligned`,
  `mi_zalloc_aligned`, `mi_realloc`, `mi_realloc_aligned`, records per
  `(kind, PIE-relative return site)` count/bytes/size histogram, and (with
  `SITE_SAMPLE=1`) one 14-frame backtrace per allocation into `SITE_OUT`.
- `alloc-sites.sh` wraps `syms.sh` and `alloc-sites.gdb` (defaults
  `SITE_SAMPLE=1`, `SITE_FRAMES=14`).
- `alloc-sites-report.py` symbolizes with `nm -n` + `c++filt`, groups by the
  first non-generic caller, labels one-time vs repeated stacks, and optionally
  estimates per-site allocator instructions.

```sh
R0=/home/josh/repos/laputa-systems/forge/.work/wt/meta-isa-r0/.work
FB=$R0/x/crabc-forge/x86_64-unknown-linux-musl/dist/xsh
LB=$R0/x/crabc-llvm/x86_64-unknown-linux-musl/dist/xsh
M=/home/josh/repos/laputa-systems/forge/.work/wt/meta-isa-alloc/research/meta-isa/crabc/method
cd "$R0/src/xsh/bench/stdlib-port"

# Per-binary symbol addresses
sh "$M/syms.sh" "$FB"   # identical to method/syms-forge.txt
sh "$M/syms.sh" "$LB"   # recorded in method/syms-llvm.txt

# Exact allocation/free counts (counts, not sampled)
for build in forge llvm; do
  bin=$FB; [ "$build" = llvm ] && bin=$LB
  syms=$(sh "$M/syms.sh" "$bin")
  for w in mime_batch quote_batch cli_repeated_parse; do
    nice -n 15 env -i PATH=/usr/bin:/bin \
      MEASURE_SYMS="$syms" MEASURE_OUT="/tmp/r4-alloc/$build-$w.tsv" \
      setarch x86_64 -R gdb -q -batch -x "$M/measure.gdb" --args "$bin" "$w.xsh"
  done
done

# Full backtrace site capture (one BT per allocation)
for build in forge llvm; do
  bin=$FB; [ "$build" = llvm ] && bin=$LB
  nice -n 15 sh "$M/alloc-sites.sh" "$bin" "/tmp/r4-alloc/sites-$build" \
    mime_batch quote_batch cli_repeated_parse
done

# Summarize one TSV; --instructions/--alloc-share are optional (see estimate note)
python3 "$M/alloc-sites-report.py" /tmp/r4-alloc/sites-forge/sites-mime_batch.tsv "$FB" \
  --instructions 61804498 --alloc-share 18.08
```

Exact retired instruction totals and allocator/copy shares are from
`docs/research/meta-isa/r4-first-checkpoint.md` (`instructions:u` from
`perf stat`; allocator shares period-weighted over ~20,000 samples per
workload):

| workload | `instructions:u` | allocator+free share | allocator+free instr |
|---|---:|---:|---:|
| `mime_batch` | 61,804,498 | 18.08% | 11,174,253 |
| `quote_batch` | 11,407,706 | 12.35% | 1,408,852 |
| `cli_repeated_parse` | 19,516,526 | 11.80% | 2,302,950 |

A `perf stat -x, -e instructions:u` re-run on this host reproduced these totals
within 0.01% (`mime_batch` 61,803,212–61,804,362; `quote_batch`
11,407,730–11,407,885; `cli_repeated_parse` 19,515,401–19,515,403). No cycle
figures were taken or used; none are reported here.

**Allocator-instruction estimate used in the site tables.** For each site:
`est_alloc_instr = (allocator+free instr) * site_weight / total_weight`,
where `site_weight = mi_malloc + mi_zalloc + 4 * mi_realloc`. The 4x realloc
weight follows the measured `r4-first-checkpoint` split for `quote_batch`:
`mi_realloc` + `block::relocate` is ~2.1% for 2,013 reallocs versus
`mi_malloc` 4.23% for 18,905 calls (~4–5x per call). Free instructions are
not backtraced per site, so they are distributed proportionally to allocation
weight. This column is a **ranking estimate**, not an exact hardware count.
Cycle-free counts (`count`, `bytes`, `mi_free`) are exact gdb totals.

---

## 1. LLVM vs Forge allocation/free counts (same XSH source)

Both builds execute the same XSH source and Crabc memory functions. Counts are
exact gdb entry counts from `measure.gdb`.

| workload | build | `mi_malloc` | `mi_zalloc` | `mi_realloc` | total allocs | `mi_free` | request bytes |
|---|---|---:|---:|---:|---:|---:|---:|
| `mime_batch` | LLVM | 195,960 | 32 | 1,035 | **197,027** | 184,609 | 11,518,536 |
| `mime_batch` | Forge | 195,963 | 29 | 1,035 | **197,027** | 184,609 | 11,518,538 |
| `quote_batch` | LLVM | 18,902 | 31 | 2,013 | **20,946** | 7,555 | 2,871,010 |
| `quote_batch` | Forge | 18,905 | 28 | 2,013 | **20,946** | 7,555 | 2,871,012 |
| `cli_repeated_parse` | LLVM | 39,074 | 31 | 1,471 | **40,576** | 27,715 | 4,505,346 |
| `cli_repeated_parse` | Forge | 39,077 | 28 | 1,471 | **40,576** | 27,715 | 4,505,348 |

Notes:

- **Compare `mi_*` totals only.** Forge also hits its `__rust_alloc`
  wrapper (`rust_alloc` 195,932 / 18,877 / 39,049; `rust_alloc_zeroed`
  29 / 28 / 28) before tail-calling `mi_malloc`/`mi_zalloc`; LLVM hits only
  the `mi_*` entries. The shim hits are not additive. `rust_realloc` is
  1,064 / 2,039 / 1,497 on both builds.
- The only difference is allocation-kind attribution: Forge has +3
  `mi_malloc` and −3 `mi_zalloc` vs LLVM on every workload; the grouped total
  is exactly equal and request bytes differ by 2 B (Forge higher).
- Backtrace byte sums (sum of the allocation-size argument over all BT rows)
  equal the request-byte totals exactly; all six captures exited normally
  (`SITES_DONE ... bts=197027/20946/40576`).
- `libc_malloc=6`, `libc_free=3`, `libc_realloc=1` on every run of either
  build. Aligned `mi_*_aligned` entries were zero.
- Copy routine counts differ substantially (Forge is lower, matching the
  earlier copy finding), which is **not** allocation elimination:

| workload | build | `memcpy` | `memmove` | `memcmp` |
|---|---|---:|---:|---:|
| `mime_batch` | LLVM / Forge | 111,616 / 41,735 | 1,838 / 1,245 | 36,400 / 23,638 |
| `quote_batch` | LLVM / Forge | 11,163 / 4,738 | 1,820 / 1,240 | 27,423 / 15,929 |
| `cli_repeated_parse` | LLVM / Forge | 25,248 / 4,742 | 1,956 / 1,340 | 47,126 / 29,902 |

**Conclusion for requirement 1:** LLVM removes zero allocations and zero
frees versus Forge. Compiler-side allocation elimination is not the lever on
these workloads.

---

## 2. Top allocation sites and classification

Site grouping takes the first non-generic caller from the 14-frame gdb
backtrace, after stripping Rust hash suffixes and Forge
`forge.shared.N`/`forge.param.N` outlined frames. `one-time` means any frame
is in `OnceLock`/`call_once_force`/ApiSpec/registry initialization or the
stack has no evaluator frame; `repeated` means an evaluation stack. Inlining
differences between builds are discussed after the Forge tables.

### `mime_batch` — Forge top sites (197,027 allocations)

| # | site (source evidence) | kind / count | % all | est. alloc instr | life | class | assessment |
|---|---|---|---:|---:|---|---|---|
| 1 | `mime::insert_entry` — `src/modules/mime.rs:101-120`, called from `builtin_table` `:54-79` per `mime_table` `:43-52` | `mi_malloc` 94,000 | 47.71% | 5,248,435 | repeated | **b** | Rebuilds the static builtin table on every `lookup_ext` (1,000 builds; 156 allocs/build with row 2). Cache the static builtin table and avoid per-row `exts.collect`/`ext.clone`/`mime.to_string`/`exts.clone`; still read `/etc/mime.types` per call to preserve the comment at `:43-52`. |
| 2 | `<String as Clone>::clone` — `mime.rs:113,116` via `insert_entry`; `:18` `.cloned()` | 64,508 | 32.74% | 3,601,766 | repeated (64,505; 3 prepare) | **b** | 62,000 from `insert_entry` ext/mime/exts clones + 1,500 from `lookup_ext`; eliminate via cached builtin and borrow matched entry when constructing the result. LLVM reports part of this work as `normalize_ext` 25,000. |
| 3 | `mime::lookup_ext` — `mime.rs:13-18` | 7,500 | 3.81% | 418,758 | repeated | **b + d** | Key normalization/entry clone/borrowable work is **b**; final owned `Value` record/strings returned by `mime_entry_value` (`:122-136`) is **d** while ownership semantics stay. |
| 4 | `signature::convert_type` — `src/modules/signature.rs:973-1030` under ApiSpec init `:87-130` | 2,252 | 1.14% | 125,739 | one-time | **d** (one-time) | Owned `Type` boxes/maps stored for process lifetime in ApiSpec; not a loop lever. Some trimming would be an ordinary source representation change, but one-time. |
| 5 | `unique_sorted_fields` — `src/runtime/value.rs:155-170`, via `RecordMap::from` `:546-555`/`from_name_values` `:395-398` | 2,086 | 1.06% | 116,471 | repeated (2,000; 86 startup) | **b** | Two Vec allocations per small record (`names`, `values`), including one per mime result; construct the two-field shaped record without the `Vec<(Name,Value)>` roundtrip. |
| 6 | `ExplicitFrames::eval_expr_view` — `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs:8021` | 2,001 | 1.02% | 111,725 | repeated | **b** | Boxed continuation/state allocations per expression (function-level attribution; no DWARF lines). Reuse/arena state; low priority relative to #1–#2. |
| 7 | `ExplicitFrames::step_module_arguments` — `explicit_run.rs:12121-12180`, `Box::new(ModuleArgumentsState)` at `:12143` | 2,000 | 1.02% | 111,669 | repeated | **b** | 2 allocations per module call (112/96 B); inline/arena argument continuation state. |
| 8 | `RecordMap::from` — `value.rs:546-555` | 2,000 | 1.02% | 111,669 | repeated | **b** | 128 B allocation per mime result record construction; construct shaped record directly (same fix cluster as #5/#9). |
| 9 | `lowered_record_from_runtime` — `src/runtime/eval/lowered_ops.rs:1539-1561` | 2,000 | 1.02% | 111,669 | repeated | **b** | Per-result `Vec::with_capacity` + `Arc::new(record)` Value→Lowered conversion; return `LoweredValue` directly from native result or avoid the roundtrip. |
| 10 | `<str as Display>::fmt` — `lowered_str_arg_owned` `lowered_run.rs:2327-2343`; ApiSpec `format!` `signature.rs:106-114,122-129` | 1,596 | 0.81% | 176,046 | mixed (31% repeated) | **b** | 500 clones of mime argument Str to String (`:2334`) + 1,092 one-time op-name `format!` buffers; borrow `&str` for the argument and store op-name pieces without startup `format!`. |
| 11 | `mime::lookup_path` — `mime.rs:21-28`; `path_extensions` `:142-155` | 1,500 | 0.76% | 83,752 | repeated | **b** | Per-call `split('.').collect::<Vec<_>>()`, suffix `Vec`, `join(".")` and lowercase String; iterate suffixes over borrows/slices. |
| 12 | `OnceLock<ApiSpec>::initialize` — `signature.rs:87-130` (`from_canonical_registry`) | 1,006 | 0.51% | 61,530 | one-time | **d** (one-time) | Owned ApiSpec graph construction; once per process. |

Remaining repeated mime sites: `indexed_eager_atom_value` 1,000 (**b**,
`indexed_run.rs:336` literal `Arc::from`), `lowered_list_from_runtime` 1,000
(**b**, `lowered_ops.rs:1612-1618`), `<PathValue>::display` 500 (**b**,
path literal display per loop iteration), `alloc::str::join_generic_copy` 500
(**b**, suffix join), all within the class (b) cluster. Remaining one-time
sites include `ApiSpec::from_signatures` 977, `xsh_registry::signature::result`
912, `native_operation_index::{closure#0}` 787 (lazy `OnceLock`, once even
though reached during eval), `module_sig` 641, `convert_module_fn_sig` 464,
`Box<Type>::clone` 428, and registry record/map builders (~3.3k total); all
are one-time persistent initialization (**d**/low-headroom **b**).

**Mime host overlay (class c candidate).** `mime_table()` reads
`/etc/mime.types` on every call (`mime.rs:43-52`) and `apply_mime_types`
(`:81-99`) parses rows into `insert_entry`. On this host
`/etc/mime.types` is absent (`ls: /etc/mime.types: No such file or
directory`), so that branch allocates zero times in the measured capture.
Caching the static `builtin_table` does not change host-overlay semantics: the
overlay can still be read/applied per lookup. Any caching of the overlay
itself would need a runtime policy (e.g., stat/read) and is not a compiler
capability. Measured class (c) allocations: **0**.

**Mime headroom summary:** top two repeated class (b) sites alone are 158,505
allocations (80.4% of all, 87.6% of repeated) and estimate 8,850,201 allocator
instructions (~14.3% of the 61.8M retired instructions, 79.2% of the
11.17M allocator+free estimate). The top 14 repeated class (b) sites total
181,010 allocations and estimate ~10.11M allocator instructions (~16.4% of
retired instructions). This is an upper bound on allocator-only savings; the
surrounding hash insertion/string work also disappears in practice.

### `quote_batch` — Forge top sites (20,946 allocations)

| # | site (source evidence) | kind / count | % all | est. alloc instr | life | class | assessment |
|---|---|---|---:|---:|---|---|---|
| 1 | `signature::convert_type` — `signature.rs:973-1030` | 2,252 | 10.75% | 117,574 | one-time | **d** (one-time) | Persistent ApiSpec type graph; not a repeated lever. |
| 2 | `shlex::quote_word` — `src/modules/shlex.rs:8-29`, called by `join` `:31-36` | `mi_malloc` 1,000 + `mi_realloc` 1,000 | 9.55% | 261,043 | repeated | **b** | 1,000 calls (5 words × 200 rounds): safe words do `value.to_string()` at `:16`, quoted words start `String::from("'")` at `:19` and push (realloc). Make `join` write into one output buffer and borrow safe words; removes per-word String/realloc and intermediate `Vec<String>` (`:34`). Ranked #1 by estimated allocator instructions because realloc×4 weight. |
| 3 | `<str as Display>::fmt` — `core::fmt::format` from ApiSpec `format!` at `signature.rs:106-114,122-129`; 2 from checker | `mi_malloc` 576 + `mi_realloc` 518 | 5.22% | 138,249 | one-time | **b** (one-time) | 1,092 formatted op names at startup; store static `(&str,&str)` pairs / format lazily; one-time, not repeated. |
| 4 | `OnceLock<ApiSpec>::initialize` — `signature.rs:87-130` | 1,006 | 4.80% | 57,534 | one-time | **d** (one-time) | Owned ApiSpec initialization. |
| 5 | `lowered_str_list_arg` — `src/runtime/eval/lowered_run.rs:2517-2554`, clone at `:2541` | 1,002 | 4.78% | 52,313 | repeated | **b** | Clones all 1,000 `words` entries into `Vec<String>` for `shlex.join`; pass borrowed list/iterator (`&[LoweredValue]` or `&[Arc<str>]`) and let `join` borrow. |
| 6 | `indexed_eager_atom_value` — `indexed_run.rs:319-350`, `Arc::from` at `:336-337` | 1,001 | 4.78% | 52,261 | repeated | **b** | Five literal strings ×200 rounds each get a new `Arc<str>`; cache static literal Arcs per instruction / use a borrowed `StrView` for atoms. |
| 7 | `ApiSpec::from_signatures` — `xsh_registry::signature` | 977 | 4.66% | 54,767 | one-time | **d** (one-time) | Registry ApiSpec graph construction. |
| 8 | `xsh_registry::signature::result` | 912 | 4.35% | 47,614 | one-time | **d** (one-time) | Builds `Result` type nodes in registry. |
| 9 | `native_operation_index::{closure#0}` — `signature.rs:657-699` | 787 | 3.76% | 51,582 | one-time | **d** (one-time) | Lazy `OnceLock` index; 787 allocs once, not per workload iteration. |
| 10 | `xsh_registry::signature::module_sig` | 641 | 3.06% | 43,490 | one-time | **d** (one-time) | Registry signature graph. |
| 11 | `Box<Type>::clone` | 523 | 2.50% | 27,305 | one-time (2.7% repeated) | **d** (one-time) | Registry/ApiSpec type cloning; 151 allocations repeated during eval are a small representation-clone residue. |
| 12 | `signature::convert_module_fn_sig` — `signature.rs:906-919` | 464 | 2.22% | 24,225 | one-time | **d** (one-time) | Converts registry module signatures to owned ApiSpec signatures once. |

Remaining repeated quote sites are interpreter per-iteration allocations:
`Evaluator::eval_indexed_expr_inner` 202, `LoweredValue::clone` 202,
`ExplicitFrames::eval_expr_view` 201, `eval_inline_operand` 196,
`lowered_method_value` 196 (~996 allocations total, all **b**, low priority:
avoid cloning lowered values/boxed states per loop iteration). All one-time
registry/map builders (`BTreeMap` 329+319, `name_type_map` 324,
`net_constants` 324, `value_methods` 317, `method_map` 286, `build_api_spec`
234, `NativeMethodEffectRules` 181, `BuiltinCheckTables` 151, etc) are
persistent initialization (**d** one-time / optional low-headroom source
trims); codec/IniParser startup sites (92+90+86) are prepare-time, not
workload.

**Quote repeated summary:** 5,156 repeated allocations total (24.6% of
20,946); the top three repeated sites are 4,003 allocations (77.6% of
repeated) and estimate 365,617 allocator instructions (~3.2% of 11.4M
retired instructions). `quote_batch`'s raw allocation percentages are
dominated by one-time ApiSpec initialization (15,790 allocations, 75.4%);
removing repeated quote allocations alone is below a 5% total-instruction
threshold, though it is a straightforward source fix and removes ~78% of
repeated allocation operations.

### `cli_repeated_parse` — Forge top sites (40,576 allocations)

| # | site (source evidence) | kind / count | % all | est. alloc instr | life | class | assessment |
|---|---|---|---:|---:|---|---|---|
| 1 | `<str as Display>::fmt` — `lowered_str_list_runtime_arg` at `lowered_run.rs:3628` (`value.to_string()`); 1,092 ApiSpec `format!` | `mi_malloc` 5,378 + `mi_realloc` 518 | 14.53% | 381,359 | mixed (81.4% repeated) | **b** | 4,800 allocations = 120 operand strings cloned per parse ×40 parses (`Value::Str` -> `String`) plus 1,092 one-time ApiSpec op names. Change the boundary to borrow `&[Arc<str>]`/`&[String]` (or move owned strings) instead of cloning every arg; `cli.parse` does not need owned copies of `-I` tokens/option names. LLVM attributes the same work to `lowered_str_list_runtime_arg` 4,840. |
| 2 | `cli::push_positional_value` — `src/modules/cli.rs:2343-2367` | 3,400 (`mi_malloc` 3,240 + `mi_realloc` 160) | 8.38% | 198,614 | repeated | **b** | 1,600 positional files ×2 `Arc<str>` allocations (`output.insert(Arc::from(name),...)` `:2364` and `sources.insert(Arc::from(name),...)`/`"argv"` `:2365`), plus repeated list `Vec` growth (`:2358`). Reuse pre-interned spec `Arc<str>` keys and a static `"argv"` value; pre-size/retain list where allowed. Final result storage is **d**, per-insert keys/clones are **b**. |
| 3 | `cli::ArgParseState::set_option_value` — `cli.rs:2240-2295` | 3,400 (`mi_malloc` 3,240 + `mi_realloc` 160) | 8.38% | 198,614 | repeated | **b** | 1,600 `-I` option sets ×2 allocations (24 B `Arc<str>` key/`"argv"` value + 7 B `name.to_string()` for `present` at `:2293`) plus list growth (`:2285`). Reuse spec name `Arc`/static `"argv"`, store present keys as borrowed name ids/`&str` instead of `String`. |
| 4 | `cli::parse_scalar_word` — `cli.rs:2915-2925`, `:2917` | 3,200 | 7.89% | 163,805 | repeated | **b/d** | Copies 1,600 positional + 1,600 option raw strings into `Value::Str(raw.into())` Arcs. Avoid the duplicate copy by sharing/moving argv-owned `Arc<str>`/`String` through the parse path; the final output field ownership copy is **d** if the API keeps independent owned values. |
| 5 | `cli::ArgParseState::parse_short_options` — `cli.rs:2177-2238`, `:2180-2182` | 3,200 | 7.89% | 163,805 | repeated | **b** | Per `-I` token (1,600): `short.char_indices().collect::<Vec<_>>()` (64 B×1,600) and `ch.to_string()` (1 B×1,600). Iterate chars without collecting a Vec and look up the slice `&short[pos..]`/one-char `&str` without allocating a String. |
| 6 | `signature::convert_type` — `signature.rs:973-1030` | 2,252 | 5.55% | 115,278 | one-time | **d** (one-time) | Persistent ApiSpec type graph. |
| 7 | `<String as Clone>::clone` — `cli.rs:2135` (`present.insert((*name).clone(), true)`) and `short_option_specs` | 1,687 | 4.16% | 86,356 | repeated (1,680; 7 prepare) | **b** | 1,600 size-5 clones of the positional option name per parse (`present` map key); represent `present` with `&str`/name id or otherwise avoid per-positional String clone. 80 from short option spec cloning at `:2332`. |
| 8 | `<Arc<str> as From<&str>>::from` — `set_option_value` (`cli.rs:2285,2292`) | 1,600 | 3.94% | 81,903 | repeated | **b** | Per-option `Arc::from(name)` key allocation; reuse the `Arc<str>` already held by `OptionSpec`/spec maps instead of rebuilding `"include"` every call. |
| 9 | `OnceLock<ApiSpec>::initialize` — `signature.rs:87-130` | 1,006 | 2.48% | 56,410 | one-time | **d** (one-time) | Persistent ApiSpec. |
| 10 | `ApiSpec::from_signatures` | 977 | 2.41% | 53,697 | one-time | **d** (one-time) | Persistent registry graph. |
| 11 | `xsh_registry::signature::result` | 912 | 2.25% | 46,685 | one-time | **d** (one-time) | Persistent registry graph. |
| 12 | `native_operation_index::{closure#0}` — `signature.rs:657-699` | 787 | 1.94% | 50,575 | one-time | **d** (one-time) | Lazy once initialization, not repeated. |

Remaining repeated CLI sites include `unique_sorted_fields` 332 (72.3%
repeated, **b**), `LoweredValue::into_value` 321 (**b**),
`Evaluator::eval_indexed_expr_inner` 282 (**b**), `cli::defaults` 240 (**b**:
rebuilds default `Value`s every parse; could reuse prepared defaults),
`indexed_eager_atom_value` 161 (**b**), `step_module_arguments` 160 (**b**),
`ValueView::push_display` 153 (**b**), `LoweredValue::clone` 124 (**b**),
`ExplicitFrames::eval_expr_view` 120 (**b**). One-time registry/build sites
continue with `module_sig` 641, `Box<Type>::clone` 621, `convert_module_fn_sig`
464, bulk maps 330+319, etc (**d** one-time).

**CLI repeated summary:** 24,110 repeated allocations (59.4% of 40,576); the
five largest repeated sites (`Display::fmt` repeated 4,800 +
`push_positional_value` 3,400 + `set_option_value` 3,400 +
`parse_scalar_word` 3,200 + `parse_short_options` 3,200) total 18,004
(74.7% of repeated). Their estimated allocator-instruction total is ~0.97M
(adjusting the mixed `Display::fmt` estimate to its 4,800 repeated calls:
~0.246M + 0.199M + 0.199M + 0.164M + 0.164M), ~5.0% of the 19.52M retired
instructions; adding `String::clone` (86k) and `Arc<str>::from` (82k) brings
the top repeated cluster to ~1.14M (~5.8% of total, ~50% of allocator+free).

### LLVM attribution comparison (same totals, different per-site split)

LLVM inlines several helpers that Forge keeps as separate symbols/frames, so
the same allocation totals split differently. The top LLVM sites by count are:

| workload | LLVM top sites (count, % all) |
|---|---|
| `mime_batch` | `mime::insert_entry` 128,000 (65.0%); `mime::normalize_ext` 25,000 (12.7%); `mime::lookup_ext` 9,000 (4.6%); `hashbrown::RawTable::reserve_rehash` 4,000 (2.0%, 4.44 MB); `OnceLock<ApiSpec>` 2,088; `unique_sorted_fields` 2,086; `convert_type` 2,019; `eval_expr_view` 2,000; `step_module_arguments` 2,000; `RecordMap::from` 2,000; `lowered_record_from_runtime` 2,000 |
| `quote_batch` | `OnceLock<ApiSpec>` 2,088 (10.0%); `convert_type` 2,019 (9.6%); `shlex::quote_word` 2,000 (9.5%); `build_api_spec` 1,747 (8.3%); `lowered_str_list_arg` 1,002; `indexed_eager_atom_value` 1,001; `native_operation_index` 787; `module_sig` 641; `Box<Type>::clone` 523 |
| `cli_repeated_parse` | `set_option_value` 5,000 (12.3%); `lowered_str_list_runtime_arg` 4,840 (11.9%); `parse_values` 4,800 (11.8%); `push_positional_value` 3,400; `parse_scalar_word` 3,200; `OnceLock<ApiSpec>` 2,088; `convert_type` 2,019; `build_api_spec` 1,747; `native_operation_index` 787; `module_sig` 641 |

Forge attributes `normalize_ext` (LLVM 25,000), `parse_values` (LLVM 4,800),
`lowered_str_list_runtime_arg` (LLVM 4,840), and hashbrown table growth (LLVM
4,000) into callers like `insert_entry`, `String::clone`, `Display::fmt`,
`short_option_specs`, etc. **Do not compare per-function counts across
builds 1:1**; compare totals (equal) and source-level clusters (equal).
This attribution limit is why the source evidence below is stated at the
XSH function/line level.

---

## 3. Classification and removal assessment per class

### (a) Compiler capability Forge lacks — **STOP**

Evidence: exact gdb counts show LLVM and Forge have identical
`mi_malloc + mi_zalloc + mi_realloc` totals (197,027 / 20,946 / 40,576),
identical `mi_free` (184,609 / 7,555 / 27,715), and 2-byte request-byte
difference. LLVM does not eliminate any allocation that Forge performs.
The only build differences are (i) Forge's `__rust_alloc` wrapper call
overhead and (ii) copy/memcmp call counts, where Forge is already lower.
No class (a) site exists; there is no evidence for a compiler allocation
capability gap to implement.

### (b) Ordinary XSH source change — **GO**

Evidence, ranked by measured headroom:

1. **`mime` builtin table rebuild** (class b; `mime.rs:43-120`): 1,000
   `lookup_ext` calls each build `builtin_table()` and clone all rows;
   `insert_entry` 94,000 + `String::clone` 64,508 + `lookup_ext` 7,500
   = ~166k allocations, with `insert_entry` + `String::clone` alone
   estimating ~8.85M allocator instructions (~14.3% of total instructions).
   Cache the static builtin table outside `mime_table()` and look up borrowed
   entries, while still reading/applying `/etc/mime.types` each call. This
   preserves the documented overlay semantics (comment `mime.rs:43-45`) and
   removes the dominant cost on this host without any compiler change.
   Also fix `path_extensions` (`:142-155`) to avoid per-call Vec/join/lowercase
   allocations and avoid the `mime_entry_value`/`RecordMap`/lowering roundtrip
   copies (`:122-136`, `value.rs:155-170`, `lowered_ops.rs:1539-1561`).
2. **CLI parse path** (class b; `cli.rs`, `lowered_run.rs`): 4,800 argv
   String clones in `lowered_str_list_runtime_arg` (`lowered_run.rs:3628`),
   3,400 + 3,400 key/value/list allocations in
   `push_positional_value`/`set_option_value`, 3,200 `parse_scalar_word`
   copies, 3,200 `parse_short_options` Vec + per-char String allocations,
   1,600 `String::clone` present keys and 1,600 `Arc<str>` keys. Borrow or
   move argv strings across the native boundary, iterate `char_indices`
   directly, and reuse pre-interned option-name `Arc<str>`/static `"argv"`
   values. Top five repeated sites alone estimate ~0.97M allocator
   instructions (~5.0% of total; ~5.8% including the next two key/clone
   sites).
3. **Quote path** (class b; `shlex.rs`, `lowered_run.rs`,
   `indexed_run.rs`): `shlex::quote_word` 2,000 allocations
   (1,000 malloc + 1,000 realloc) from per-word String creation; make
   `shlex::join` write quotes into one output `String` and borrow safe words.
   `lowered_str_list_arg` 1,002 clones all 1,000 words to `Vec<String>`;
   accept borrowed elements. `indexed_eager_atom_value` 1,001 allocates a new
   `Arc<str>` for each evaluated string literal; cache literal Arcs/use
   borrowed StrView. Top three repeated sites estimate ~366k allocator
   instructions (~3.2% of quote total), on 78% of repeated allocations
   (one-time ApiSpec init dominates raw quote totals).
4. **Interpreter per-call boxes/values** (class b, lower priority):
   `ExplicitFrames::eval_expr_view`/`step_module_arguments` (~4k allocations
   in `mime_batch`, ~400 in quote/cli), `unique_sorted_fields`/`RecordMap`
   building (~2k in mime), and `LoweredValue`/`eval_inline_operand` clones
   (~1k in quote/cli). These are ordinary interpreter/runtime source
   opportunities (arena/inline state, shaped records, avoiding Value roundtrips)
   but smaller than the table/CLI/shlex clusters.

Verdict **GO** for class (b) source work: no new compiler capability or
semantic contract is needed; each fix belongs in XSH Rust source and can be
validated directly against the same gdb/instruction checks. This task made no
source edits; the recommendation is a follow-up scope.

### (c) Needs information neither compiler has — **STOP**

The only genuine missing-information site is the host overlay in
`mime_table()`:

- `mime.rs:43-52`: every extension lookup rebuilds the table and reads
  `/etc/mime.types`; the comment states the host overlay is observed at each
  call, including each suffix `lookup_path` tries (`:21-28`).
- `apply_mime_types` (`:81-99`) parses overlay rows into `insert_entry`.
- The compiler cannot know whether `/etc/mime.types` exists or its contents
  at a given lookup; neither can it know whether the file changed between
  suffix tries inside `lookup_path`.

However, **the host overlay is absent on this host** (`/etc/mime.types` does
not exist), so the overlay branch contributes **0 allocations** in the
measured captures. The 158,508+ allocations attributed to `insert_entry` and
`String::clone` are all from the static `builtin_table()`, which is class (b)
and removable while still reading the host overlay on every lookup. Caching
the overlay itself would need a runtime observation policy/tradeoff (e.g.,
stat/read each call) and would be a source-level design decision, not a
compiler capability; no measured class (c) headroom justifies semantic
contract machinery or a separate MetaISA layer. **STOP.** A follow-up can
re-run `alloc-sites.sh` on a host where `/etc/mime.types` exists if overlay
behavior needs its own evidence, but that would still be a source-policy
question rather than a general compiler contract.

### (d) Not removable — **STOP**

These allocations are required by the current ownership/API contracts and
are not reducible by a compiler contract or by deleting the allocation in
place:

- Final returned owned values from native calls: `mime_entry_value`
  (`mime.rs:122-136`) returns owned strings/list/record; `lookup_ext`'s final
  value allocation is required while returning owned `Value`.
- CLI result ownership: `parse_scalar_word`'s final `Value::Str` copy
  (`cli.rs:2917`) if the API requires independently owned output strings;
  output/source RecordMap entries and repeated list storage
  (`push_positional_value:2354-2365`, `set_option_value:2280-2293`) once
  copies/keys are reused.
- `shlex::join`'s final output `String` (the joined result necessarily owns
  its bytes; per-word intermediates are class b, the result is not).
- One-time persistent ApiSpec/registry graphs: `convert_type` (2,252),
  `OnceLock<ApiSpec>::initialize` (1,006), `ApiSpec::from_signatures` (977),
  `result` (912), `native_operation_index` (787), `module_sig` (641),
  `convert_module_fn_sig` (464), plus registry BTreeMap/record builders.
  These are once per process and structurally required by the current owned
  representation; they are not a repeated-work lever. Some individual buffers
  could be trimmed by source representation changes, but that is class (b)
  one-time work, not removable-by-contract.

**STOP** for class (d); the residual allocations are the ownership floor.

---

## Limits and unverified cases

- **No DWARF line info** in either Rust binary (`Cargo.toml` release profile
  `debug = 0`, `strip = "debuginfo"`). Backtraces resolve function symbols
  only; source `file:line` evidence above comes from reading the pinned XSH
  source at `bd94e6f0`, not from debug line records. Exact inlined statement
  attribution inside a function is therefore inferred, not proven.
- **Inlining/outlining shifts per-function counts** across compilers (see
  LLVM attribution table). Totals and request bytes match exactly; top-site
  rankings are build-specific and must be compared at the source-cluster
  level.
- **Allocator instruction estimates are estimates**, derived from the
  r4-first-checkpoint period-weighted allocator+free share and proportional
  allocation counts with a 4× realloc weight. Free instructions are not
  per-site backtraced. `instructions:u` totals are exact hardware counts
  from `perf stat`; no cycle figures were measured, so no busy-host cycle
  label applies.
- **Host overlay untested**: `/etc/mime.types` is absent on this host; the
  class (c) `apply_mime_types` branch has zero observations and could change
  counts materially on a host with that file. Re-run before relying on mime
  counts on another host.
- **LLVM retired instructions not measured here**: LLVM-vs-Forge proof is
  allocation/free counts (required); allocator-instruction headroom estimates
  use Forge `instructions:u` and shares.
- **One-time vs repeated classification** uses stack markers (`OnceLock`,
  `call_once_force`, prepare/registry frames, no evaluator frame); exact
  prepare/repeated split shifts by ~15 allocations between builds due to
  inlining boundaries.
- `perf record` call-graph modes (`dwarf`/`fp`/`lbr`) were unavailable under
  `perf_event_paranoid=2`; this is not a blocker because gdb backtraces
  supply symbolization and `measure.gdb` supplies exact allocation counts.
  `perf record` sampling shares are not used for the site tables.
- Aligned `mi_*_aligned` allocation entries were zero in all runs; free-site
  backtraces were not captured (global `mi_free` counts come from
  `measure.gdb`).
- No compiler/XSH source or pinned binary was modified; helper wrapper was
  validated by reproducing `quote_batch` site TSV byte-for-byte
  (`cmp` identical), and `syms.sh` Forge output matched `syms-forge.txt`
  byte-for-byte.
