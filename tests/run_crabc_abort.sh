#!/bin/sh
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
check_map() {
    awk -v profile="${1:-crabc-abort}" -v lib=/crabc -v deps=/stage -v out=/build -f "$root/scripts/linux/crabc-abort-map.awk"
}
valid='0 0 4 4 /crabc/crti.o:(.init)
0 0 4 4 /crabc/crtn.o:(.fini)
4 4 4 4 /crabc/rcrt1.o:(.text)
8 8 4 4 /crabc/libc.a(c.c.8331c771fc0c2e43-cgu.0001.rcgu.o):(.text)
c c 4 4 /build/probe.probe.abcd-cgu.0.rcgu.o:(.text)
10 10 4 4 /stage/libstd-1234.rlib(std-1234.std.abc-cgu.0.rcgu.o):(.text)'
if printf '%s\n' "$valid" | check_map 2>/dev/null; then
    echo "accepted a map without the owned allocator" >&2
    exit 1
fi
valid="$valid
14 14 4 4 /crabc/libc.a(c.crabc_allocator-fb0a68eda79c97bc.crabc_allocator.6bfe1cfbe9a3d44d-cgu.00.rcgu.o.rcgu.o):(.text)"
printf '%s\n' "$valid" | check_map
provider='18 18 4 4 /crabc/libcrabc-unwind.a(crabc-unwind.o):(.text)'
runtime='1c 1c 4 4 /stage/libpanic_unwind-123.rlib(panic_unwind.rcgu.o):(.text)'
printf '%s\n' "$valid" "$provider" "$runtime" | check_map crabc-unwind
for missing in "$runtime" "$provider"; do
    if printf '%s\n' "$valid" "$missing" | check_map crabc-unwind 2>/dev/null; then
        echo "accepted an incomplete diagnostic runtime" >&2
        exit 1
    fi
done
for extra in '/crabc/libunwind.a(unwind.o)' '/crabc/libcrabc-unwind.a(foreign.o)' '/crabc/libc.a(mimalloc.o)'; do
    if printf '%s\n' "$valid" "$provider" "$runtime" "20 20 4 4 $extra:(.text)" | check_map crabc-unwind 2>/dev/null; then
        echo "accepted $extra with the diagnostic runtime" >&2
        exit 1
    fi
done
if check_map </dev/null 2>/dev/null; then exit 1; fi
for bad in '/crabc/libc.a(mimalloc-v3.5.0-static.o)' '/crabc/libunwind.a(unwind.o)' \
    '/stage/libpanic_unwind-123.rlib(panic_unwind.rcgu.o)' '/stage/libunwind-123.rlib(unwind.rcgu.o)' \
    '/stage/libcompiler_builtins-123.rlib(popcountdi2.o)' '/stock/libstd-123.rlib(std.rcgu.o)'; do
    if printf '%s\n%s\n' "$valid" "14 14 4 4 $bad:(.text)" | check_map 2>/dev/null; then
        echo "accepted $bad" >&2
        exit 1
    fi
done
if error=$(TARGET=aarch64-apple-darwin "$root/scripts/forge-sysroot.sh" /dev/null crabc-abort 2>&1); then
    exit 1
fi
case $error in
    *"Linux musl TARGET"*) ;;
    *) echo "$error" >&2; exit 1 ;;
esac
check_elf() {
    awk -v "target=${1:-aarch64-unknown-linux-musl}" -f "$root/scripts/linux/crabc-abort-elf.awk"
}
elf="Type: DYN
Machine: AArch64
GNU_STACK 0 0 0 0 0 RW 0
GNU_RELRO 0
0 (FLAGS_1) NOW PIE
Relocation section '.rela.dyn' at offset 0x2b8 contains 1 entries:
0 0 R_AARCH64_RELATIVE 412a
Symbol table '.dynsym' contains 1 entries:"
printf '%s\n' "$elf" | check_elf
relaxed='1: 0 0 NOTYPE GLOBAL DEFAULT UND __tls_get_addr'
symtab="Symbol table '.symtab' contains 2 entries:"
x86=$(printf '%s\n' "$elf" | awk '{gsub("AArch64", "X86-64"); gsub("R_AARCH64", "R_X86_64")} 1')
printf '%s\n%s\n%s\n' "$x86" "$symtab" "$relaxed" | check_elf x86_64-unknown-linux-musl
# The dynamic table is the last one in $x86.
if printf '%s\n%s\n' "$x86" "$relaxed" | check_elf x86_64-unknown-linux-musl 2>/dev/null; then
    echo "accepted a dynamic __tls_get_addr" >&2
    exit 1
fi
for bad in "$symtab
$relaxed" '0 (NEEDED) libc.so' 'INTERP' '0 0 R_AARCH64_JUMP_SLOT' \
    '1: 0 0 FUNC GLOBAL DEFAULT UND exit' '1: 0 0 FUNC GLOBAL DEFAULT 1 _Unwind_Backtrace'; do
    if printf '%s\n%s\n' "$elf" "$bad" | check_elf 2>/dev/null; then
        echo "accepted $bad" >&2
        exit 1
    fi
done
echo "ok   Crabc static PIE map rejects foreign, C and unwinding providers"
