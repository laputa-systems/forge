set -eu
export LC_ALL=C
unset __FORGE_LLVM_CODEGEN
p=${1:?give absolute Forge plugin}
test "$(rustc -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_DUMP_MIR=1 rustc --edition=2024 --crate-name minwire --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static "-Zcodegen-backend=$p" --emit=obj -o forge.o wire.rs > forge.log 2>&1 || { cat forge.log >&2; exit 1; }
test -z "$(nm -u forge.o)"
objdump -d forge.o > forge.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' forge.dis; then exit 1; fi
for f in min32 max32 sign32 min64 max64 sign64; do grep -F "machine code of $f (before register allocation)" forge.log; done
cc -O2 -fno-fast-math -no-pie wire.c forge.o -o forge.wire
./forge.wire
