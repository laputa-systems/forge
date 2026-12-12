#!/bin/sh
set -eu
cd "$(dirname "$0")"
r=${RUSTC:?set RUSTC to the matching absolute rustc path}
p=$1
test "$("$r" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
sha256sum "$p"
export FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1
set -- --edition=2024 --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static -Cno-redzone=y -Cembed-bitcode=no -Clto=off --emit=obj "-Zcodegen-backend=$p"
for name in identity forward cast wide-to-int int-to-wide unrelated-bitcast heap-bitcast arithmetic vector sret indirect rust-sret rust-complex c-unwind integer; do
  printf '#![no_std]\n#![feature(f128, repr_simd)]\n' > "$name.rs"
  case "$name" in
    identity) echo '#[unsafe(no_mangle)] pub extern "C" fn f(a:f128)->f128 { a }' ;;
    forward) echo 'unsafe extern "C" { fn ext(a:u64,b:u64,c:u64,d:u64,e:u64,q:f128,f:u64)->f128; } #[unsafe(no_mangle)] pub extern "C" fn f(a:u64,b:u64,c:u64,d:u64,e:u64,q:f128,f:u64)->f128 { unsafe { ext(a,b,c,d,e,q,f) } }' ;;
    cast) echo '#[unsafe(no_mangle)] pub extern "C" fn f(a:f128)->u64 { a as u64 }' ;;
    wide-to-int) echo '#[unsafe(no_mangle)] pub fn f(a:f128)->u128 { a as u128 }' ;;
    int-to-wide) echo '#[unsafe(no_mangle)] pub fn f(a:u128)->f128 { a as f128 }' ;;
    unrelated-bitcast) echo '#[unsafe(no_mangle)] pub fn f(a:f128)->i128 { unsafe { core::mem::transmute(a) } }' ;;
    heap-bitcast) echo '#[unsafe(no_mangle)] pub unsafe fn f(a:*const f128)->u128 { unsafe { (*a).to_bits() } }' ;;
    arithmetic) echo '#[unsafe(no_mangle)] pub extern "C" fn f(a:f128,b:f128)->f128 { a+b }' ;;
    vector) echo '#[repr(simd)] pub struct V([u64; 2]); #[unsafe(no_mangle)] pub extern "C" fn f(a: V)->V { a }' ;;
    sret) echo '#[repr(C)] pub struct Big { a: f128, b: u64, c: u64 } #[unsafe(no_mangle)] pub extern "C" fn f(a: Big)->Big { a }' ;;
    indirect) echo '#[unsafe(no_mangle)] pub extern "C" fn f(p: extern "C" fn(f128)->f128, a:f128)->f128 { p(a) }' ;;
    rust-sret) echo '#[repr(C)] pub struct Mixed { q:f128, extra:u64 } #[unsafe(no_mangle)] pub fn f(a:Mixed)->Mixed { a }' ;;
    rust-complex) echo '#![feature(complex_numbers)] use core::num::Complex; #[unsafe(no_mangle)] pub fn f(a:Complex<f128>)->Complex<f128> { a }' ;;
    c-unwind) echo '#[unsafe(no_mangle)] pub extern "C-unwind" fn f(a:f128)->f128 { a }' ;;
    integer) echo '#[unsafe(no_mangle)] pub extern "C" fn f(a:u64)->u64 { a }' ;;
  esac >> "$name.rs"
  if FORGE_AUDIT_X86_NONE_QUAD_TRANSPORT=1 "$r" "$@" -o "$name.audit.o" "$name.rs" >"$name.audit.log" 2>&1; then exit 92; fi
  test ! -e "$name.audit.o"
  case "$name" in
    identity) expect='1 bodies, 2 quad slots, 0 calls; no artifact emitted' ;;
    forward) expect='1 bodies, 4 quad slots, 1 calls; no artifact emitted' ;;
    cast|wide-to-int|int-to-wide|arithmetic) expect='unsupported MIR assignment' ;;
    vector) expect='requires the `sse` target feature|non-direct scalar ABI slot' ;;
    sret|indirect|rust-sret|rust-complex|unrelated-bitcast|heap-bitcast) expect='non-direct scalar ABI slot' ;;
    c-unwind) expect='f128 transport requires extern C or direct Rust with panic=abort' ;;
    integer) expect='no typed direct f128 slots' ;;
  esac
  grep -E "$expect" "$name.audit.log"
done
if "$r" "$@" -o identity.normal.o identity.rs >identity.normal.log 2>&1; then exit 93; fi
test ! -e identity.normal.o
grep -E 'supports integer ABI|x86_64-unknown-none' identity.normal.log
"$r" "$@" -o integer.normal.o integer.rs
test -s integer.normal.o
