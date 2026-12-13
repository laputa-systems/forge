#!/bin/sh
# Directly test the already-pinned private Rust worker ABI in separate links.
set -eu
mode=${1:?pass reference or candidate}
provider=${2:?pass an absolute pinned LLVM archive or Forge object}
out=${3:?pass a fresh absolute scratch output directory}
lld=${RUST_LLD:?set pinned absolute rust-lld}
case "$provider:$out:$lld" in /*:/*:/*) ;; *) exit 92;; esac
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
cmp=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3cmp3cmpC4f128EB6_
unord=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3cmp5unordC4f128EB6_
roots='__eqtf2 __getf2 __gttf2 __letf2 __lttf2 __netf2 __unordtf2'
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
case "$mode" in
    reference) expected=dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a;;
    candidate) expected=8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5;;
    *) exit 93;;
esac
printf '%s  %s\n' "$expected" "$provider" | sha256sum -c -
mkdir -m 700 "$out"
cd "$out"
case "$mode" in
    reference)
        member=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.05.rcgu.o
        ar p "$provider" "$member" > original.o
        # Reference weak binding only; its CGU numbering is not Forge ownership.
        for symbol in $roots; do
            test "$(nm --defined-only "$provider" 2>/dev/null | awk -v s="$symbol" '$NF == s && $(NF-1) == "W" { n++ } END { print n+0 }')" = 1
        done;;
    candidate)
        cp "$provider" original.o
        # This consolidated probe intentionally does NOT pass the weak-export gate.
        for symbol in $roots; do
            test "$(readelf -sW original.o | awk -v s="$symbol" '$NF == s && $4 == "FUNC" && $5 == "GLOBAL" && $6 == "HIDDEN" { n++ } END { print n+0 }')" = 1
        done;;
esac
for symbol in "$cmp" "$unord"; do
    test "$(readelf -sW original.o | awk -v s="$symbol" '$NF == s && $4 == "FUNC" && $5 == "LOCAL" && $7 ~ /^[0-9]+$/ { n++ } END { print n+0 }')" = 1
done
# Test copy only: expose exactly the existing local functions, without patching instructions.
objcopy --globalize-symbol="$cmp" --globalize-symbol="$unord" original.o exposed.o
for obj in original exposed; do
    objdump -s "$obj.o" | sed '/file format/d' > "$obj.bytes"
    readelf -rW "$obj.o" | awk '$3 ~ /^R_X86_64_/ { $2=""; print; next } { sub(/ at offset 0x[[:xdigit:]]+ contains /, " contains "); print }' > "$obj.reloc"
done
cmp original.bytes exposed.bytes
cmp original.reloc exposed.reloc
cc -c "$src/../asterinas-binary128-add-oracle/start.S" -o start.o
compile() {
    cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float -DRUST_WORKERS "$@" "$src/driver.c"
}
compile -o positive.o
link() {
    if [ "$mode" = reference ]; then "$lld" "$@" "$provider"; else "$lld" "$@"; fi
}
set -- -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
if link "$@" start.o positive.o original.o -o private > private.log 2>&1; then exit 94; fi
test ! -e private
for symbol in "$cmp" "$unord"; do
    grep -F "undefined symbol: $symbol" private.log
    set -- "$@" "--trace-symbol=$symbol"
done
link "$@" -Map workers.map start.o positive.o exposed.o -o workers > workers.trace
test -z "$(nm -u workers)"
readelf -lW workers > workers.phdrs
if grep -q INTERP workers.phdrs; then exit 95; fi
for symbol in "$cmp" "$unord"; do
    test "$(grep -cF "definition of $symbol" workers.trace)" = 1
    grep -F "exposed.o: definition of $symbol" workers.trace
done
timeout 15s ./workers
for wrong in WRONG_LIMB_ORDER WRONG_ENUM_CONTRACT; do
    compile "-D$wrong" -o wrong.o
    link "$@" start.o wrong.o exposed.o -o "wrong-$wrong" > wrong.trace
    status=0
    timeout 15s "./wrong-$wrong" || status=$?
    test "$status" = 21
done
sha256sum original.o exposed.o workers
printf '460,304 pairs, 920,608 private Rust enum/bool checks (%s); three negative controls passed\n' "$mode"
