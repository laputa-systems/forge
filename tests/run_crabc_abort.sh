#!/bin/sh
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
check_map() {
    awk -v lib=/crabc -v deps=/stage -v out=/build -f "$root/scripts/linux/crabc-abort-map.awk"
}
valid='4 4 4 4 /crabc/rcrt1.o:(.text)
8 8 4 4 /crabc/libc.a(c.c.8331c771fc0c2e43-cgu.0001.rcgu.o):(.text)
c c 4 4 /build/probe.probe.abcd-cgu.0.rcgu.o:(.text)
10 10 4 4 /stage/libstd-1234.rlib(std-1234.std.abc-cgu.0.rcgu.o):(.text)'
printf '%s\n' "$valid" | check_map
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
echo "ok   Crabc static PIE map rejects foreign, C and unwinding providers"
