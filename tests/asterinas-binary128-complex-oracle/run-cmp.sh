#!/usr/bin/env bash
# The executable links only selected Forge objects and the independent integer oracle.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
leaves=$(realpath "${1:?EXACT_COMPLEX_CMP_WITNESS}")
provider=$(realpath "${2:?ISOLATED_FORGE_COMPARATOR_OBJECT}")
out=${3:?NEW_DIRECTORY}
mkdir -m 700 "$out"
cd "$out"
printf '%s  %s\n' 8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5 "$provider" | sha256sum -c -
name() {
    local symbol
    symbol=$(nm -g --defined-only "$leaves/$1.o" | awk '$2 == "T" { print $3 }')
    [[ $symbol =~ ^_R[[:alnum:]_]+$ ]]
    printf '"%s"' "$symbol"
}
cat >start.S <<'ASM'
.text
.globl _start
_start:
    call probe_main
    mov %eax, %edi
    mov $60, %eax
    syscall
.section .note.GNU-stack,"",@progbits
ASM
cc -c -o start.o start.S
compile() {
    cc -std=c11 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -mno-sse -mno-mmx \
       "-DORIGINAL_NAN=$(name "$2")" "-DORIGINAL_INF=$(name "$3")" \
       "-DORIGINAL_NE=$(name ne)" "-DORIGINAL_LT=$(name lt)" \
       -c "$here/probe-cmp.c" -o "$1.o"
}
entries=("$leaves"/{is-nan,is-infinite,ne,lt}.o)
compile good is-nan is-infinite
ld -static -o probe start.o good.o "${entries[@]}" "$provider"
test -z "$(nm -u probe)"
if readelf -lW probe | grep -E "INTERP|DYNAMIC"; then exit 2; fi
if objdump -d probe | grep -Ei "%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)"; then exit 3; fi
timeout 20s ./probe
compile swapped is-infinite is-nan
ld -static -o bad start.o swapped.o "${entries[@]}" "$provider"
rc=0
timeout 20s ./bad || rc=$?
test "$rc" = 1
if ld -static -o missing start.o good.o "${entries[@]}" 2>missing.log; then
    echo 'missing provider unexpectedly linked' >&2
    exit 1
fi
for name in __eqtf2 __netf2 __lttf2; do grep -F "$name" missing.log >/dev/null; done
echo '262512 pairs passed six independent word checks each; swapped leaves and missing provider rejected'
sha256sum probe "${entries[@]}"
