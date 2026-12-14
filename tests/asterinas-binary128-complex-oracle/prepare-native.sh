#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Test-link inputs only. Never rewrite or publish a compiler archive.
set -eu
export LC_ALL=C
[ "$#" = 2 ] || { echo 'usage: prepare-native.sh RAW_PROVIDER_DIR NEW_LINK_INPUT_DIR' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
input=$(realpath "$1")
(cd "$input"; sha256sum -c "$src/native-source.sha256")
mkdir -m 700 "$2"; out=$(realpath "$2"); cd "$out"
while read -r hash name; do
    test -f "$input/$name"; test ! -L "$input/$name"
    cp "$input/$name" "$name"
done <"$src/native-source.sha256"
# The two leaf objects are identical including all local data/relocations.
cmp div-05.o ilogb-05.o; cmp div-07.o ilogb-07.o
rm ilogb-05.o ilogb-07.o
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
relocs() { objdump -r -j "$1" "$2" | sed -n '4,$p'; }
bytes() { objcopy --dump-section "$1=$3" "$2" "$temp/unused.o"; test -s "$3"; }
same() {
    left=$1 right=$2 section=.text.$3
    bytes "$section" "$left" "$temp/left"
    bytes "$section" "$right" "$temp/right"
    cmp "$temp/left" "$temp/right"
    relocs "$section" "$left" >"$temp/reloc.left"
    relocs "$section" "$right" >"$temp/reloc.right"
    cmp "$temp/reloc.left" "$temp/reloc.right"
    # Remaining partial overlaps have no relocation into local data or code.
    # The sole exception is the UB check's original, relocation-free local runtime.
    if [ -s "$temp/reloc.left" ]; then
        [ "$left:$right" = div-11.o:ilogb-11.o ]
        [ "$(grep -c 'R_X86_64_' "$temp/reloc.left")" = 1 ]
        grep -F "$ub_local-0x0000000000000004" "$temp/reloc.left" >/dev/null
    fi
}
ub=_RNvNtCs0A0OkH3uqB4_4core9ub_checks17check_language_ubCs2aF6zGDbjex_17compiler_builtins
ub_local=_RNvNvNtCs0A0OkH3uqB4_4core9ub_checks17check_language_ub7runtimeCs2aF6zGDbjex_17compiler_builtins
same div-11.o ilogb-11.o "$ub"
same div-11.o ilogb-11.o "$ub_local"
test "$(nm -g --defined-only --format=posix div-11.o | awk '{print $1}')" = "$ub"
rm div-11.o
# Explicit original CGU pairs only. Closure/global counts are rechecked below.
for file in scale-01.o scale-14.o ilogb-03.o ilogb-14.o; do
    group=${file#*-}
    primary=div-$group
    nm -g --defined-only --format=posix "$file" | awk '{print $1}' | sort >"$temp/redundant"
    nm -g --defined-only --format=posix "$primary" | awk '{print $1}' | sort >"$temp/primary"
    comm -12 "$temp/primary" "$temp/redundant" >"$temp/shared"
    case $file in
        scale-01.o|ilogb-03.o) want=1 ;;
        scale-14.o|ilogb-14.o) want=3 ;;
    esac
    test "$(wc -l <"$temp/shared")" -eq "$want"
    set --
    while IFS= read -r sym; do
        for owner in "$primary" "$file"; do
            readelf -sW "$owner" | awk -v n="$sym" '$NF==n && $4=="FUNC" && $5=="GLOBAL" && $6=="HIDDEN" {n_ok++} END {exit n_ok!=1}'
        done
        same "$primary" "$file" "$sym"
        set -- "$@" --localize-symbol "$sym"
    done <"$temp/shared"
    objcopy "$@" "$file" "$temp/reconciled.o"
    mv "$temp/reconciled.o" "$file"
done
: >"$temp/defs"
for file in *.o; do nm -g --defined-only --format=posix "$file" | awk '{print $1}' >>"$temp/defs"; done
test -z "$(sort "$temp/defs" | uniq -d)"
