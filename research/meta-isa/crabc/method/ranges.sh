#!/bin/sh
# Emit runtime address ranges for allocator and copy symbols of the pinned xsh.
set -eu
[ "$#" -ge 1 ] || { echo "usage: ranges.sh XSH [BASE]" >&2; exit 2; }
bin=$1
base=${2:-0x7ffff5c00000}
nm -S -n --defined-only "$bin" |
    awk '$3 ~ /^[TtWw]$/ && $4 != "" {print $1, $2, $4}' |
    while read -r off size name; do
        case $name in
            memcpy|memmove|memset|__memcpy_fwd) category=copy ;;
            memcmp) category=memcmp ;;
            *xsh_allocator*|*___rust_alloc|*___rust_realloc|*___rust_dealloc|*___rust_alloc_zeroed)
                category=alloc
                ;;
            *) continue ;;
        esac
        start=$((base + 0x$off))
        end=$((start + 0x$size))
        [ "$end" -gt "$start" ] || continue
        printf '%012x\t%012x\t%s\t%s\n' "$start" "$end" "$category" "$name"
    done | sort
