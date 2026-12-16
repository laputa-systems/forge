# Asterinas freestanding build-std baseline

The fixture follows the default kernel ELF build at
[Asterinas 5c35fa56](https://github.com/laputa-systems/asterinas/tree/5c35fa56ec8e1427dbfcddb32c2acf0f07243fc5).
Cargo rebuilds the standard crates from rust-src. No historical guest,
captured rustc arguments or frontier diagnostics are required.

## Kernel inputs

| Source in Asterinas | Setting |
| --- | --- |
| `rust-toolchain.toml`, `osdk/src/arch.rs` | `nightly-2026-11-09`, `Arch::X86_64` selects `--target x86_64-unknown-none` |
| `osdk/src/commands/util.rs` | `-Zbuild-std=core,alloc,compiler_builtins -Zbuild-std-features=compiler-builtins-mem` |
| `osdk/src/cli.rs`, `osdk/src/config/scheme/action.rs` | OSDK appends environment RUSTFLAGS to the configured flags. The fixture assumes an empty input and coverage off. The root `OSDK.toml` supplies no extra kernel rustflags. The root `.cargo/config.toml` selects registries only. |
| `osdk/src/commands/build/mod.rs`, `build_kernel_elf` | `-C link-arg=-Tx86_64.ld -C relocation-model=static -C relro-level=off -C force-unwind-tables=yes --check-cfg cfg(ktest) -C no-redzone=y -C target-feature=+ermsb` |
| `osdk/src/base_crate/mod.rs` | The generated binary uses `osdk/src/base_crate/x86_64.ld.template` and copies the workspace profiles. The fixture extracts that linker script at the pin and defines its entry symbol. |
| `Makefile`, `osdk/src/config/scheme/action.rs`, root `Cargo.toml` | Default `RELEASE=0 RELEASE_LTO=0` selects dev, panic = unwind in the manifest, opt-level 0, debuginfo 2, no explicit CGU count or LTO. RELEASE=1 selects release with thin LTO and unwind. RELEASE_LTO=1 selects release-lto with full LTO, abort and one CGU. Only dev is exercised here. |

Check the target defaults with
`rustc +nightly-2026-11-09 -Zunstable-options --print target-spec-json --target x86_64-unknown-none`.
The code model is kernel, the ABI is softfloat and the features are
`-mmx,-sse,-sse2,-sse3,-ssse3,-sse4.1,-sse4.2,-avx,-avx2,+soft-float`
before OSDK adds ermsb. The target defaults to panic abort. Cargo passed
no explicit `-C panic` in the observed dev invocations. Unwind tables
are forced for backtraces. The PIE and +crt-static flags in
`osdk/src/commands/build/bin.rs` apply to linux-bzimage-setup separately.

## Replay on x86-64 Linux musl

Install the pinned toolchain with rustc-dev, rust-src, llvm-tools-preview
and the x86_64-unknown-none target for the isolated rustc probe.
Set ASTERINAS to a Git checkout containing the commit if it is outside
`$HOME/repos/laputa-systems/asterinas`. Run from the Forge root.

```sh
export TMPDIR="$PWD/.work/tmp"
mkdir -p "$TMPDIR"
export PLUGIN="$TMPDIR/backend09/debug/librustc_codegen_forge.so"
CARGO_TARGET_DIR="$TMPDIR/backend09" CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=0 RUSTC_WRAPPER=kache \
  RUSTFLAGS='-Ctarget-feature=-crt-static -Clink-arg=-fuse-ld=mold' \
  cargo +nightly-2026-11-09 build --locked --offline -p rustc_codegen_forge
tests/run_x86_none_build_std.sh
```

Each run prints its fresh working directory. Inspect `llvm.log`, `forge.log`
and `units` there. Host build scripts use rustc's default backend. With
incremental builds disabled and the LLVM selector cleared, the wrapper
requires a fresh Forge object emission record in `units.<crate>.*` for
each target invocation before recording it. All four crates must appear.
The allocator always fails. This is a cross-link test with no kernel boot
or runtime claim.

The isolated `unwind.rs` compiler-builtins crate forces a multiply rewrite
to its own C ABI definition. The probe requires the relocation to
`__muldf3`. Removing the audited definition's assignment from
`!fn_abi.can_unwind` in `base.rs` fails compilation with `nounwind=false`.
The wrapper must reject both a successful LLVM object and a missing plugin.
Run `PLUGIN=llvm dash tests/run_x86_none_build_std.sh` and repeat with
`PLUGIN="$TMPDIR/missing.so"` to check rejection at the script entry point.

For the pinned source and target, `readelf -Ws` on each builtins rlib
reports `__muldf3` as `WEAK HIDDEN` with LLVM and `WEAK DEFAULT` with
Forge. Both keep weak binding. The graph rejects duplicate soft-float
definitions including local shadows. At link time, `owners.awk` matches
final ELF symbols against the union of both archives' global definitions,
then checks each live address and owning object in rust-lld's `units.map`
against the exact Forge rlib path. Rechecking with LLVM as the expected
owner must fail. This covers the linked fixture only.

## Whole-archive check

The same replay uses Linux x86-64 binutils and saves temporary objects
for the Forge compiler-builtins invocation only. `archive.sh` matches
the 16 CGU names and byte counts against Forge's emission log, checks
the exact member list, then compares each Rust object and CGU 07's
stack assembly byte for byte against rustc's saved files. It records
the object, archive and plugin hashes in `builtins.sha256`. The two
metadata members must contain no allocated or code sections.

The replay deletes the stack member, duplicates CGU 00 and replaces
CGU 00 with the corresponding LLVM object under the Forge name in
three separate copies. The first two must fail the inventory check
and the third must fail the byte comparison.

`ld -r --whole-archive` links the intact archive into `whole.o`.
The result must define the assembly's stack probe, have no undefined
symbols and use only the observed x86-64 32, 64, PC32 and PLT32
relocations. This verifies the saved objects from this build. It
does not independently prove every calling convention, verify the
contents of Rust metadata or establish which archive a kernel used.

## Results

At Forge `65d2d136` (plugin SHA-256
`a259c1a5e607b6de781b69ccf49ad61185492bfc961778a66dd688fac8159968`),
LLVM linked. Running `nm llvm/x86_64-unknown-none/debug/none-builtins`
showed `__udivti3`, `__floatuntidf`, `__divdf3` and `__multf3`.
Forge reached compiler_builtins 0.1.160 and refused libm's
`acos::r` in CGU 0 with “recursive freestanding soft-float lowering to
__muldf3 is forbidden while building compiler-builtins”. The fixture
itself had not reached Forge code generation.

1. With whole-crate helper resolution, the same call fails the ABI check.
   Both carrier signatures are `(i64, i64) -> i64`, but Forge recorded
   `nounwind=false` for the definition. The helper graph rejects it.
2. Preserving rustc's unwind fact for local definitions gets past that
   check. The next failure is in libm's `Float::roundeven` with
   “unsupported freestanding soft-float operation nearest”.
3. Integer ties-to-even lowering for f32 and f64 lets Forge build core,
   compiler_builtins and alloc. All four target invocations selected the
   plugin. The script exits 1 during fixture code generation at
   `__multiboot_boot` with “freestanding x86-64 supports integer ABI and
   values only (no variadics or hosted stack protector)”. The f128 path
   remains in the fixture. No Forge ELF was linked.

## Archive difference after the third fix

From the printed run directory, compare the two rlibs. The pinned Cargo
on this host uses the following layout.

```sh
export LC_ALL=C
for b in llvm forge; do
    set -- "$b"/x86_64-unknown-none/debug/build/compiler_builtins/*/out/libcompiler_builtins-*.rlib
    ar t "$1" > "$b.members"
    nm -gj --defined-only "$1" > "$b.names"
    sort -u "$b.names" > "$b.sorted"
done
wc -l *.members *.sorted
comm -23 llvm.sorted forge.sorted
comm -13 llvm.sorted forge.sorted
```

| Inventory | LLVM | Forge |
| --- | ---: | ---: |
| Metadata members | 2 | 2 |
| CGU objects | 16 | 8 |
| Separate assembly objects | 0 | 1 |
| Unique defined global names | 1822 | 1409 |
| Names starting with `__` | 155 | 105 |

Of 489 LLVM-only names, 403 are Rust-mangled, 50 start with `__` and
36 are f16/f128 math functions. All 76 Forge-only names are Rust-mangled.
Both archives define `__udivti3`, `__floatuntidf` and `__divdf3`.
Only LLVM defines `__multf3`, `__floatuntitf` and `__extenddftf2`.

The pinned rust-src `library/compiler-builtins/libm/configure.rs` reads
`CARGO_CFG_TARGET_HAS_RELIABLE_F16` and `CARGO_CFG_TARGET_HAS_RELIABLE_F128`.
Only LLVM's log shows the corresponding `cargo:rustc-cfg=f16_enabled` and
`cargo:rustc-cfg=f128_enabled`. Forge reports both capabilities as false
in `crates/rustc_codegen_forge/src/lib.rs`. The remaining work includes
freestanding wide-float transport and arithmetic, qualifying the missing
providers, and linking the unchanged fixture. Symbol counts alone cannot
establish ABI or arithmetic correctness.

## Freestanding binary128

Disassemble the LLVM reference with
`objdump -d --disassemble=__multiboot_boot llvm/x86_64-unknown-none/debug/none-builtins`.
The two operands of `__multf3` occupy rdi/rsi and rdx/rcx, low word
first. The result is in rax/rdx. Use the i128 carrier for scalar f128
on this target and retain the Rust source and destination types for
conversions. In particular u128 to f128 still needs `__floatuntitf`.
With this change alone the original boot function passes the integer
guard. The linker reports only `__floatuntitf`, `__extenddftf2` and
`__multf3` missing.

On x86-64 Linux the script compiles `quad.rs` with LLVM and Forge using
the pinned x86_64-unknown-none rust-std component. Each caller runs
against each rebuilt archive. The static links use the arithmetic
probe's `start.S` and no host libraries. Section garbage collection
keeps unrelated LLVM math routines out of the executable.

The fixture's six live double-underscore providers must be imports in
both callers. The probe divides 9 × 2^80 + 3 by 3 as u128 (`__udivti3`).
Converting the quotient and divisor to f64 (`__floatuntidf`) and
dividing (`__divdf3`) gives exactly 2^80 after rounding. Converting the
integer quotient and that result to f128 and multiplying gives
3 × 2^160 + 2^80. LLVM can fold the checked quotient's conversion.
A second product, (2^80 + 1) × 1.5, exercises both conversions
(`__floatuntitf`, `__extenddftf2`) and both return words of `__multf3`.
Further cases check signed arithmetic, comparisons and casts.

As a negative control, the host C compiler builds the same division
operation with the hosted XMM calling convention in `hosted.c`. Both
freestanding callers must link with that strong `__divdf3` definition
and the Forge archive, then return exactly 4 for the incorrect f64 bits.
A crash or timeout fails the control. This checks the observed helper
calls in a Linux process. It does not establish every archive ABI,
exercise kernel execution or replace the object provenance check.

## Archive with binary128 providers

The exact target with both opt-in and no-fallback enabled now reports
`target_has_reliable_f128`. The separate math capability stays off.
Compiler-builtins sets `f128_enabled`. Direct binary128 helper calls
participate in the archive's signature, unwind and cycle checks.
Both backends link the unchanged fixture. The Forge ELF defines
`__multiboot_boot` and the three helpers above and has no undefined
symbols. All four target invocations in `units` select Forge.

Repeat the archive comparison above. Both archives contain two metadata
members and 16 Rust CGU objects. Forge has one additional assembly
object for CGU 07. LLVM defines 1,822 unique globals including 155
`__` names. Forge defines 1,649 including 135 `__` names. Of the
272 LLVM-only names, 234 are Rust-mangled. All 99 Forge-only names
are Rust-mangled. Mangled names include crate and instantiation
identities and are counted separately from runtime entry points.

### Half-precision exceptions

Forge cannot yet legalize F16 through its freestanding integer carrier
pass. It keeps `target_has_reliable_f16` off. In pinned rust-src,
`compiler-builtins/libm/configure.rs` consequently omits `f16_enabled`.
The following table accounts for every LLVM-only unmangled definition.

| Reason for exclusion | Names |
| --- | --- |
| Half arithmetic and comparisons in `src/float` require f16 operands | `__addhf3`, `__subhf3`, `__mulhf3`, `__eqhf2`, `__nehf2`, `__gehf2`, `__gthf2`, `__lehf2`, `__lthf2`, `__unordhf2` |
| Conversions in `float/extend.rs` and `float/trunc.rs` require a half input or result, including the GNU bit wrappers and both binary128 bridges | `__extendhfdf2`, `__extendhfsf2`, `__extendhftf2`, `__truncdfhf2`, `__truncsfhf2`, `__trunctfhf2`, `__gnu_f2h_ieee`, `__gnu_h2f_ieee` |
| Complex arithmetic in `float/complex` requires half components | `__rust_divhc3`, `__rust_mulhc3` |
| Half math exports in `src/math/mod.rs` require the f16 libm implementations | `ceilf16`, `copysignf16`, `fabsf16`, `fdimf16`, `floorf16`, `fmaf16`, `fmaxf16`, `fmaximum_numf16`, `fmaximumf16`, `fminf16`, `fminimum_numf16`, `fminimumf16`, `fmodf16`, `rintf16`, `roundevenf16`, `roundf16`, `sqrtf16`, `truncf16` |

From the run directory, these checks show no references to those
providers in the rebuilt libraries and no explicit f16 use in the
pinned Asterinas Rust sources. Revisit the exclusion if either gains
a user. This does not cover a full kernel dependency build or boot.

```sh
comm -23 llvm.sorted forge.sorted | rg -v '^_R' > missing
nm -uj forge/x86_64-unknown-none/debug/build/*/*/out/*.rlib > undef
sort -u undef > undef.sorted
comm -12 missing undef.sorted
nm -u forge/x86_64-unknown-none/debug/none-builtins
git -C "${ASTERINAS:-$HOME/repos/laputa-systems/asterinas}" grep -nE '\bf16\b' 5c35fa56 -- '*.rs'
```
