set -eu
export LC_ALL=C
unset __FORGE_LLVM_CODEGEN
plugin=${1:-}
test "$(rustc -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
sysroot=$(rustc --print sysroot)
host=$(rustc -vV | sed -n 's/^host: //p')
test "$host" = x86_64-unknown-linux-musl
ld="$sysroot/lib/rustlib/$host/bin/rust-lld"
archive="$sysroot/lib/rustlib/x86_64-unknown-none/lib/libcompiler_builtins-68b5b34057f62820.rlib"
printf '%s  %s\n' 0846208dbcb73062d5a47114af46a54734e74fedca78f608459d0604fcbd2036 "$archive" | sha256sum -c -
printf '%s\n' __adddf3 __addsf3 __divdf3 __divsf3 __muldf3 __mulsf3 __subdf3 __subsf3 | sort > expected.undefined
common='--edition=2024 --crate-name arithwire --crate-type=lib --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static'
rustc $common --emit=obj -o llvm.o arithwire.rs
cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float driver.c -o driver.o
cc -c start.S -o start.o

check() {
  o=$1
  nm -u "$o" | awk '{print $NF}' | sort > "$o.undefined"
  diff -u expected.undefined "$o.undefined"
  readelf -rW "$o" > "$o.reloc"
  objdump -d "$o" > "$o.dis"
  if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)|[[:space:]](fld|fst|fadd|fsub|fmul|fdiv|fabs|fchs|fcom|fucom)[[:alnum:]]*[[:space:]]' "$o.dis"; then
    echo "Soft-float object uses a hardware floating register/instruction" >&2; return 1
  fi
  if "$ld" -flavor gnu -nostdlib -static --no-undefined --gc-sections -e _start start.o driver.o "$o" -o "$o.broken" > "$o.noarchive" 2>&1; then
    echo "No-archive control unexpectedly linked" >&2; return 1
  fi
  set --
  while IFS= read -r sym; do
    grep -F "undefined symbol: $sym" "$o.noarchive"
    grep -Eq "[[:space:]]${sym}[[:space:]]" "$o.reloc"
    set -- "$@" "--trace-symbol=$sym"
  done < expected.undefined
  "$ld" -flavor gnu -nostdlib -static --no-undefined --gc-sections -e _start "$@" -Map "$o.map" start.o driver.o "$o" "$archive" -o "$o.wire" > "$o.trace" 2>&1
  while IFS= read -r sym; do
    grep -E "libcompiler_builtins-[[:xdigit:]]+\\.rlib\\(.*\\): (lazy )?definition of ${sym}$" "$o.trace"
  done < expected.undefined
  test -z "$(nm -u "$o.wire")"
  if readelf -lW "$o.wire" | grep -F INTERP; then
    echo "Helper witness unexpectedly uses a host loader" >&2; return 1
  fi
  timeout 5s "./$o.wire" || { code=$?; echo "$o arithmetic witness exited $code (124=deadline)" >&2; return "$code"; }
  echo "$o: 34 IEEE integer-wire cases pass; no host libraries, exact pinned helper archive"
}

check llvm.o
if [ -n "$plugin" ]; then
  env FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_DUMP_MIR=1 rustc $common "-Zcodegen-backend=$plugin" --emit=obj -o forge.o arithwire.rs > forge.log 2>&1
  for f in add32 sub32 mul32 div32 add64 sub64 mul64 div64; do
    grep -F "machine code of $f (before register allocation)" forge.log
  done
  check forge.o
fi
