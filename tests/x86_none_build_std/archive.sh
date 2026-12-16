#!/bin/sh
set -eu
forge=$1
llvm=$2
objects=${forge%/*}
set -- "$objects"/*-cgu.00.rcgu.o
test "$#" -eq 1
first=${1##*/}
prefix=${first%00.rcgu.o}
asm=${prefix}07.rcgu.asm.o

printf '%s\n' lib.rmeta lib.rmeta-link "$asm" > expected
: > saved
for index in 00 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15; do
    member=$prefix$index.rcgu.o
    printf '%s\n' "$member" >> expected
    bytes=$(wc -c < "$objects/$member")
    printf '%s: %d\n' "${prefix#*.}$index" "$bytes" >> saved
done
sort -o expected expected
awk '/^\[forge\] cgu .*: [0-9]+ fns, [1-9][0-9]* bytes, backend / {print $3, $6}' units.compiler_builtins.* > emitted
sort -o emitted emitted
diff -u saved emitted
sha256sum "$objects"/*.o "$forge" "$PLUGIN" > builtins.sha256

check_members() {
    ar t "$1" > members || return 2
    sort -o members members || return 2
    diff -u expected members || return "$?"
    while IFS= read -r name; do
        case "$name" in
            *.o)
                ar p "$1" "$name" > member.o || return 2
                cmp "$objects/$name" member.o || {
                    test "$?" -eq 1 || return 2
                    return 3
                }
                ;;
        esac
    done < members
}

check_members "$forge"
cp "$forge" missing.a
ar d missing.a "$asm"
cp "$forge" duplicate.a
ar q duplicate.a "$objects/$first"
ar t "$llvm" > stock
stock=$(awk '/-cgu\.00\.rcgu\.o$/ {print}' stock)
ar p "$llvm" "$stock" > "$first"
test -s "$first"
cp "$forge" substituted.a
ar r substituted.a "$first"
for invalid in missing.a duplicate.a substituted.a; do
    expected_status=1
    if [ "$invalid" = substituted.a ]; then
        expected_status=3
    fi
    if check_members "$invalid" > "$invalid.log"; then
        echo "error: accepted $invalid" >&2
        exit 1
    else
        test "$?" -eq "$expected_status"
    fi
done

ar x "$forge" lib.rmeta lib.rmeta-link
objdump -h lib.rmeta lib.rmeta-link > metadata.sections
awk '/ALLOC|CODE/ {exit 1} /file format elf64-x86-64/ {n++} END {if (n != 2) exit 1}' metadata.sections
ld -r --whole-archive "$forge" --no-whole-archive -o whole.o
nm -u whole.o > whole.undefined
test ! -s whole.undefined
nm -g "$objects/$asm" > stack.symbols
grep -E ' T .*___rust_probestack$' stack.symbols > stack.definition
nm -g whole.o > whole.symbols
awk 'NR == FNR {probe = $3; next} $2 == "T" && $3 == probe {count++} END {exit count != 1}' stack.definition whole.symbols
readelf -rW whole.o > whole.relocations
awk '/R_X86_64_/ {if ($3 !~ /^R_X86_64_(32|64|PC32|PLT32)$/) exit 1; seen++} END {if (!seen) exit 1}' whole.relocations
echo "ok   whole Forge archive (16 Rust objects and stack assembly)"
