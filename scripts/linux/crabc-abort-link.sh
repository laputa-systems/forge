#!/bin/sh
set -eu
lib=${CRABC_LIB:?}
cargo=${FORGE_CARGO_BUILD:-}
case $cargo in
    '') ;;
    /*/release/build) ;;
    *) echo "expected absolute Cargo release/build directory" >&2; exit 1 ;;
esac
original=$#
set -- "$@" -static -pie --no-dynamic-linker --no-undefined --gc-sections -e _start \
    --trace "$lib/rcrt1.o" "$lib/crti.o"
next=
remaining=$original
for arg do
    [ "$remaining" -gt 0 ] || break
    remaining=$((remaining - 1))
    if [ -n "$next" ]; then
        if [ "$next" = -o ]; then
            output=$arg
            set -- "$@" -o "$output" "-Map=$output.map"
        fi
        next=
        continue
    fi
    case $arg in
        -o|-L) next=$arg ;;
        # Rust's unconditional unwind crate requests -lunwind even with panic=abort.
        # Resolve live references only through the diagnostic profile's owned archive.
        -lunwind|-lc|-lm|-ldl|-lpthread|-lrt|-lutil|-L?*) ;;
        -flavor|gnu|-static|-pie|--no-dynamic-linker|--gc-sections|-Bstatic|-Bdynamic|--as-needed) ;;
        --eh-frame-hdr|-O1|--strip-debug|--fix-cortex-a53-843419|-z|text|relro|now|noexecstack) set -- "$@" "$arg" ;;
        "$FORGE_DEPS"/libpanic_unwind-*.rlib)
            test "${FORGE_CRABC_PROFILE:-}" = crabc-unwind || exit 1
            set -- "$@" "$arg" ;;
        */libpanic_unwind-*.rlib) echo "forbidden panic_unwind" >&2; exit 1 ;;
        "$cargo"/*/*/out/lib*.rlib|"$cargo"/*/*/out/*.rcgu.o|"$cargo"/*/*/out/rustc*/symbols.o)
            test -n "$cargo" || exit 1
            set -- "$@" "$arg" ;;
        "$FORGE_DEPS"/lib*.rlib|"$FORGE_OUT"/probe.*.rcgu.o|"$FORGE_OUT"/rustc*/symbols.o) set -- "$@" "$arg" ;;
        *) echo "unadmitted Crabc input: $arg" >&2; exit 1 ;;
    esac
done
shift "$original"
if [ "${FORGE_CRABC_PROFILE:-}" = crabc-unwind ]; then
    set -- "$@" --eh-frame-hdr "$lib/libcrabc-unwind.a"
fi
exec "$FORGE_TOOLS/rust-lld" -flavor gnu "$@" "$lib/libc.a" "$lib/crtn.o" > "$output.trace"
