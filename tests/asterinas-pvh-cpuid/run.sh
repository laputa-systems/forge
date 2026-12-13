#!/bin/sh
# Compare exact x86_64-unknown-none lowering with the hardware on this Linux
# host. Only unprivileged CPUID executes; the FSGSBASE function is compile-only.
set -eu
plugin=$(realpath "${1:?pass the Forge codegen plugin}")
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
rustc=${RUSTC:-rustc}
cc=${CC:-cc}
test "$(uname -s):$(uname -m)" = Linux:x86_64
"$rustc" -vV | grep -Fx 'commit-hash: 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494'
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT HUP INT TERM
export FORGE_EXPERIMENTAL_X86_NONE=1
for backend in llvm forge; do
    set --
    if [ "$backend" = forge ]; then
        set -- "-Zcodegen-backend=$plugin"
    fi
    "$rustc" --edition=2024 --crate-type lib --target x86_64-unknown-none \
        -Cpanic=abort -Crelocation-model=static -Copt-level=2 --emit=obj "$@" "$here/query.rs" -o "$scratch/$backend.o"
    objdump -d "$scratch/$backend.o" | grep -E 'rdfsbase[[:space:]]' >/dev/null
    objdump -d "$scratch/$backend.o" | grep -E 'wrgsbase[[:space:]]' >/dev/null
    "$cc" -O2 "$here/oracle.c" "$scratch/$backend.o" -o "$scratch/$backend"
    printf '%s: ' "$backend"
    "$scratch/$backend"
done
