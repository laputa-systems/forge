#!/bin/sh
# Resolve the MEASURE_SYMS runtime-address list for an XSH binary.
# Usage: syms.sh BINARY [PIE_BASE]
# The same source (xsh bd94e6f0) built by LLVM and Forge has different symbol
# addresses, so each binary gets its own list; PIE_BASE is the fixed
# setarch x86_64 -R load base (0x7ffff5c00000).
set -eu
[ "$#" -ge 1 ] || { echo "usage: syms.sh XSH [BASE]" >&2; exit 2; }
bin=$1
base=${2:-0x7ffff5c00000}
tmp=/tmp/syms.$$
trap 'rm -f "$tmp"' EXIT
nm -n --defined-only "$bin" > "$tmp"

addr() { # PATTERN
    off=$(awk -v pat="$1" '$0 ~ pat { print $1; exit }' "$tmp")
    [ -n "$off" ] || { echo "missing symbol: $1" >&2; exit 1; }
    printf '0x%x' $((base + 0x$off))
}

SLABS=$(addr '_13xsh_allocator5class5SLABS$')
DIRECT=$(addr '_13xsh_allocator3map6DIRECT$')
printf 'SLABS=%s,DIRECT=%s' "$SLABS" "$DIRECT"
for spec in \
    'memcpy= [Tt] memcpy$' \
    'memmove= [Tt] memmove$' \
    'memset= [Tt] memset$' \
    'memcmp= [Tt] memcmp$' \
    '__memcpy_fwd= [Tt] __memcpy_fwd$' \
    'libc_malloc= [Tt] __libc_malloc_impl$' \
    'libc_free= [Tt] __libc_free$' \
    'libc_realloc= [Tt] __libc_realloc$' \
    'libc_calloc= [Tt] __libc_calloc$' \
    'rust_alloc=12___rust_alloc$' \
    'rust_realloc=14___rust_realloc$' \
    'rust_alloc_zeroed=19___rust_alloc_zeroed$' \
    'rust_dealloc=14___rust_dealloc$' \
    'mi_malloc=4capi9mi_malloc$' \
    'mi_malloc_aligned=4capi17mi_malloc_aligned$' \
    'mi_zalloc=4capi9mi_zalloc$' \
    'mi_zalloc_aligned=4capi17mi_zalloc_aligned$' \
    'mi_free=4capi7mi_free$' \
    'mi_realloc=4capi10mi_realloc$' \
    'mi_realloc_aligned=4capi18mi_realloc_aligned$'
do
    key=${spec%%=*}
    pat=${spec#*=}
    value=$(addr "$pat" 2>/dev/null) || continue
    printf ',%s=%s' "$key" "$value"
done
printf '\n'
