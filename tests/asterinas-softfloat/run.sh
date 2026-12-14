set -eu
plugin=${1:?usage: runner absolute-plugin [candidate|negative]}
mode=${2:-candidate}
unset __FORGE_LLVM_CODEGEN
export LC_ALL=C
common='--edition=2024 --crate-name softwire --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static'
rustc -vV
rustc $common --emit=obj -o llvm.o softwire.rs
check() {
  objdump -d "$1" > "$1.dis"
  if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)|[[:space:]](fld|fst|fadd|fsub|fmul|fdiv|fabs|fchs|fcom|fucom)[[:alnum:]]*[[:space:]]' "$1.dis"; then
    echo "Unexpected floating machine instructions in $1" >&2; exit 1
  fi
  test -z "$(nm -u "$1")"
  readelf -rW "$1" > "$1.reloc"
  if grep -Eq '\b(__[[:alnum:]_]+[sd]f[23]|fabsf?)\b' "$1.reloc"; then
    echo "Unexpected floating helper relocation in $1" >&2; exit 1
  fi
  cc -no-pie -o "$1.wire" driver.c "$1"
  "./$1.wire"
}
check llvm.o
# Negative controls: a hosted object should have SIMD; a missing plugin must fail.
rustc --edition=2024 --crate-name hostedwire --crate-type=lib -Copt-level=2 --emit=obj -o hosted.o softwire.rs
objdump -d hosted.o | grep -Eiq '%(xmm|ymm|zmm)[0-9]+'
if rustc $common "-Zcodegen-backend=$PWD/nonexistent-backend.so" --emit=obj -o unexpected.o softwire.rs > missing.log 2>&1; then
  echo "Missing plugin accepted" >&2; exit 1
fi
if ! env FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_DUMP_MIR=1 rustc $common "-Zcodegen-backend=$plugin" --emit=obj -o forge.o softwire.rs > forge.log 2>&1; then
  if test "$mode" = negative && grep -Eq 'freestanding x86-64.*integer ABI' forge.log; then echo "Expected current candidate refusal"; exit 0; fi
  cat forge.log >&2; exit 1
fi
test "$mode" = candidate
for f in soft_abs32 soft_abs64 soft_rust_abs32 soft_rust_abs64 soft_spill64; do
  grep -F "machine code of $f (before register allocation)" forge.log
done
check forge.o

