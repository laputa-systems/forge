set -eu
export LC_ALL=C
unset __FORGE_LLVM_CODEGEN
p=${1:-}
test "$(rustc -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
archive="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-none/lib/libcompiler_builtins-68b5b34057f62820.rlib"
printf '%s  %s\n' 0846208dbcb73062d5a47114af46a54734e74fedca78f608459d0604fcbd2036 "$archive" | sha256sum -c -
opts='--edition=2024 --crate-name casts --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static'
check() {
    o=$1
    shift
    objdump -d "$o" > "$o.dis"
    if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' "$o.dis"; then exit 1; fi
    cc -O0 -fno-fast-math -no-pie driver.c "$o" "$@" -o "$o.wire"
    "./$o.wire"
}
rustc $opts --emit=obj -o llvm.o casts.rs
check llvm.o "$archive"
if [ -n "$p" ]; then
   FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_DUMP_MIR=1 rustc $opts "-Zcodegen-backend=$p" --emit=obj -o forge.o casts.rs > forge.log 2>&1 || { cat forge.log >&2; exit 1; }
   for pair in f32_i8 f32_u16 f32_i32 f64_u32 f64_i64 f64_u64; do grep -F "machine code of cast_$pair (before register allocation)" forge.log; done
   test -z "$(nm -u forge.o)"
   check forge.o
fi
