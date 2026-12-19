#!/bin/sh
# MetaISA R0 harness: matched optimized LLVM and Forge builds of the fixtures in
# families.toml, their hashes and static shape, and paired interleaved runs.
#
#   research/meta-isa/harness.sh snapshots        clone the pinned sources, fetch the Crabc product
#   research/meta-isa/harness.sh toolchain        build the Forge plugins and CLI
#   research/meta-isa/harness.sh manifest         print the input manifest
#   research/meta-isa/harness.sh build            build kernels and programs twice, compare bytes
#   research/meta-isa/harness.sh build-kernels    build only the kernel binaries for each backend
#   research/meta-isa/harness.sh build-xsh        build XSH's dist profile with each backend
#   research/meta-isa/harness.sh build-crabc      the same kernels and XSH with Crabc's memory functions
#   research/meta-isa/harness.sh ablate           kernel instructions with one Forge pass disabled
#   research/meta-isa/harness.sh compile-cost     rustc instructions and phase times per backend
#   research/meta-isa/harness.sh shape            text bytes, instructions and stack accesses
#   research/meta-isa/harness.sh run SUITE PAIRS  kernels | kernels-v3 | kernels-crabc | programs | cargo |
#                                                 xsh | xsh-crabc | xsh-held-out | frontend
#   research/meta-isa/harness.sh summarize FILE   medians and paired ratios of a run
#   research/meta-isa/harness.sh summarize-arms FILE  medians and paired ratios of every backend pair
#   research/meta-isa/harness.sh profile SUITE N  cycles per region over the xsh or xsh-crabc workloads
#
# Environment overrides: BACKENDS (default "llvm forge"), KROOT, PROOT, CROOT,
# XROOT, PLUGIN, BASE_PLUGIN, CONSUMER_PLUGIN, BASE_CONSUMER_PLUGIN, FORGE.
# The `base` backend selects BASE_PLUGIN so an arm can run beside R0 Forge.
#
# Everything is built under .work. Runs are pinned to CORE (default 6). Builds use
# at most JOBS (default 12) jobs. Nothing here falls back from Forge to LLVM.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$ROOT/research/meta-isa
WORK=$ROOT/.work
TARGET=x86_64-unknown-linux-musl
DEVELOP=nightly-2026-11-13
CONSUMER=nightly-2026-11-09
CORE=${CORE:-6}
JOBS=${JOBS:-12}
# Overrides for an arm measured beside the R0 plugin and builds.
BACKENDS=${BACKENDS:-llvm forge}
KROOT=${KROOT:-$WORK/k}
PROOT=${PROOT:-$WORK/p}
CROOT=${CROOT:-$WORK/c}
XROOT=${XROOT:-$WORK/x}
case $KROOT in /*) ;; *) KROOT=$ROOT/$KROOT ;; esac
case $PROOT in /*) ;; *) PROOT=$ROOT/$PROOT ;; esac
case $CROOT in /*) ;; *) CROOT=$ROOT/$CROOT ;; esac
case $XROOT in /*) ;; *) XROOT=$ROOT/$XROOT ;; esac
PLUGIN=${PLUGIN:-$WORK/plugin/release/librustc_codegen_forge.so}
BASE_PLUGIN=${BASE_PLUGIN:-$WORK/plugin/release/librustc_codegen_forge.so}
CONSUMER_PLUGIN=${CONSUMER_PLUGIN:-$WORK/plugin-1109/release/librustc_codegen_forge.so}
BASE_CONSUMER_PLUGIN=${BASE_CONSUMER_PLUGIN:-$WORK/plugin-1109/release/librustc_codegen_forge.so}
FORGE=${FORGE:-$WORK/tool/release/forge}
case $PLUGIN in /*) ;; *) PLUGIN=$ROOT/$PLUGIN ;; esac
case $BASE_PLUGIN in /*) ;; *) BASE_PLUGIN=$ROOT/$BASE_PLUGIN ;; esac
case $CONSUMER_PLUGIN in /*) ;; *) CONSUMER_PLUGIN=$ROOT/$CONSUMER_PLUGIN ;; esac
case $BASE_CONSUMER_PLUGIN in /*) ;; *) BASE_CONSUMER_PLUGIN=$ROOT/$BASE_CONSUMER_PLUGIN ;; esac
case $FORGE in /*) ;; *) FORGE=$ROOT/$FORGE ;; esac
EVENTS=instructions:u,cycles:u,branch-misses:u,ls_bad_status2.stli_other:u,task-clock
KERNELS="add256 add256_wide add256_hand mul256 mul256_hand field51 checksum checksum_hand escape_scan_32 escape_scan_32_hand escape_scan_1k escape_scan_1k_hand delimiter_scan_1k delimiter_scan_1k_hand newline_count decimal_parse varint_decode bitfield_repack first_zero id_alloc id_range record_copy short_copy short_copy_hand checked_gather boxed_churn chacha20 sha512 siphash checksum_unrolled"
XSH_DEVELOPMENT="json_lines_batch fmt_batch quote_batch cli_repeated_parse text_pad_batch checksum_batch mime_batch"
KERNELS_MEMORY="record_copy short_copy short_copy_hand boxed_churn"
XSH_HELD_OUT="text_wrap_unicode ini_large_record json_path_ops"
export TMPDIR="$WORK/tmp" RUSTC_WRAPPER='' CARGO_BUILD_RUSTC_WRAPPER='' CARGO_INCREMENTAL=0 LC_ALL=C
export FORGE_HOME="$WORK/forge-home" FORGE_ALLOW_UNTRUSTED_BACKEND=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_CODEGEN_THREADS="$JOBS"
CRABC_LIBC=$WORK/crabc-product/x/crabc-static-$TARGET/sysroot/usr/lib/libc.a
mkdir -p "$TMPDIR" "$WORK/logs" "$KROOT" "$PROOT" "$CROOT" "$XROOT"

plugin_for() { # BACKEND: developer plugin for a non-LLVM backend
    case $1 in
        forge) printf '%s' "$PLUGIN" ;;
        base) printf '%s' "$BASE_PLUGIN" ;;
        *) printf '%s' "$1" ;;
    esac
}

consumer_plugin_for() { # BACKEND: consumer plugin for a non-LLVM backend
    case $1 in
        forge) printf '%s' "$CONSUMER_PLUGIN" ;;
        base) printf '%s' "$BASE_CONSUMER_PLUGIN" ;;
        *) printf '%s' "$1" ;;
    esac
}

snapshot() { # NAME SOURCE COMMIT
    dir=$WORK/src/$1
    [ -d "$dir/.git" ] || git clone -q --no-checkout "$2" "$dir"
    git -C "$dir" checkout -q --detach "$3"
    [ "$(git -C "$dir" rev-parse HEAD)" = "$3" ]
}

snapshots() {
    snapshot crabc "$HOME/repos/crabc" d783a6435c41f0878d7556039c93f2fdb12867ba
    snapshot xsh "$HOME/repos/laputa-systems/xsh" bd94e6f0365b196f1c9c794d255b0f2cdd250e51
    snapshot asterinas "$HOME/repos/laputa-systems/asterinas" d7237b01bc8532d2c4c003c2c8697563a1b18a45
    product=$WORK/crabc-product
    [ ! -e "$CRABC_LIBC" ] || return 0
    mkdir -p "$product/x"
    awk -v t=$TARGET '$1 == t { print $2; print $4 "  c.tar.xz" >"/dev/stderr" }' "$WORK/src/xsh/dev/crabc.lock" >"$product/url" 2>"$product/sum"
    read -r url <"$product/url"
    curl -fsSL -o "$product/c.tar.xz" "$url"
    (cd "$product" && sha256sum -c sum)
    tar -xJf "$product/c.tar.xz" -C "$product/x"
}

toolchain() {
    cd "$ROOT"
    RUSTFLAGS="-C target-feature=-crt-static" cargo +$DEVELOP build --release --locked -j"$JOBS" -p rustc_codegen_forge --target-dir "$WORK/plugin"
    RUSTFLAGS="-C target-feature=-crt-static" cargo +$CONSUMER build --release --locked -j"$JOBS" -p rustc_codegen_forge --target-dir "$WORK/plugin-1109"
    cargo +$DEVELOP build --release --locked -j"$JOBS" -p forge-tool --target-dir "$WORK/tool"
}

digest() {
    sum=$(sha256sum "$1")
    echo "${sum%% *}"
}
put() { printf '%s = "%s"\n' "$1" "$2"; }
ask() { # KEY COMMAND...: the first line the command prints
    key=$1
    shift
    answer=$("$@")
    put "$key" "${answer%%
*}"
}
optional() { # KEY TOOL
    if command -v "$2" >/dev/null; then ask "$1" "$2" --version; else put "$1" missing; fi
}

manifest() {
    echo '# Generated by research/meta-isa/harness.sh manifest'
    echo 'schema = 1'
    printf '\n[sources]\n'
    put forge_anchor 0dd0b476aa4dc33f1e6c88707c3d848643afab56
    ask forge_code_tree git -C "$ROOT" rev-parse 2f041bf197c69d534103d13fcf97dfeaaefede32:crates
    ask forge_anchor_code_tree git -C "$ROOT" rev-parse 0dd0b476aa4dc33f1e6c88707c3d848643afab56:crates
    for name in crabc xsh asterinas; do ask $name git -C "$WORK/src/$name" rev-parse HEAD; done
    for channel in $DEVELOP $CONSUMER; do
        printf '\n[rustc.%s]\n' "$channel"
        rustc "+$channel" -vV >"$TMPDIR/version"
        sed -n 's/^commit-hash: \(.*\)/commit = "\1"/p; s/^host: \(.*\)/host = "\1"/p; s/^release: \(.*\)/release = "\1"/p; s/^LLVM version: \(.*\)/llvm = "\1"/p' "$TMPDIR/version"
    done
    printf '\n[artifacts]\n'
    ask plugin_sha256 digest "$PLUGIN"
    ask consumer_plugin_sha256 digest "$CONSUMER_PLUGIN"
    ask forge_cli_sha256 digest "$FORGE"
    printf '\n[link]\n'
    put target $TARGET
    develop=$(rustc +$DEVELOP --print sysroot)
    consumer=$(rustc +$CONSUMER --print sysroot)
    ask rustc_self_contained_libc_sha256 digest "$develop/lib/rustlib/$TARGET/lib/self-contained/libc.a"
    ask consumer_self_contained_libc_sha256 digest "$consumer/lib/rustlib/$TARGET/lib/self-contained/libc.a"
    linker=$(clang -print-prog-name=ld.lld)
    ask linker ld.lld --version
    ask linker_sha256 digest "$linker"
    ask linker_driver clang --version
    ask crabc_product_sha256 digest "$WORK/crabc-product/c.tar.xz"
    ask crabc_libc_sha256 digest "$CRABC_LIBC"
    printf '\n[host]\n'
    ask cpu sed -n 's/^model name[^:]*: //p' /proc/cpuinfo
    put native_tier zen5
    put zen4 unavailable
    ask cpu_family sed -n 's/^cpu family[^:]*: //p' /proc/cpuinfo
    ask model sed -n 's/^model[^:n]*: //p' /proc/cpuinfo
    ask stepping sed -n 's/^stepping[^:]*: //p' /proc/cpuinfo
    ask microcode sed -n 's/^microcode[^:]*: //p' /proc/cpuinfo
    ask kernel uname -r
    ask os sed -n 's/^PRETTY_NAME="\(.*\)"/\1/p' /etc/os-release
    ask governor cat "/sys/devices/system/cpu/cpu$CORE/cpufreq/scaling_governor"
    ask scaling_driver cat "/sys/devices/system/cpu/cpu$CORE/cpufreq/scaling_driver"
    ask boost cat /sys/devices/system/cpu/cpufreq/boost
    ask smt cat /sys/devices/system/cpu/smt/active
    ask perf_event_paranoid cat /proc/sys/kernel/perf_event_paranoid
    put pinned_core "$CORE"
    printf '\n[tools]\n'
    optional perf perf
    optional objdump objdump
    optional z3 z3
    optional lean lean
}

kernels() { # CPU BACKEND OUT [RUSTFLAGS]
    cd "$HERE/kernels"
    rm -rf "$KROOT/$3"
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Ctarget-cpu=$1 ${4:-}"
    if [ "$2" = llvm ]; then
        cargo +$DEVELOP build --release --locked -j"$JOBS" --target $TARGET --target-dir "$KROOT/$3"
    else
        FORGE_BACKEND=$(plugin_for "$2") "$FORGE" +$DEVELOP build --release --locked -j"$JOBS" --no-store --no-llvm-fallback --target $TARGET --target-dir "$KROOT/$3"
    fi
}

# Crabc's memory functions, linked ahead of the self-contained musl libc so that
# musl's are never extracted from its archive.
crabc_memory() {
    rm -rf "$WORK/crabc-memory"
    mkdir "$WORK/crabc-memory"
    nm -A "$CRABC_LIBC" >"$TMPDIR/symbols" 2>/dev/null
    awk '/ T (memcpy|memmove|memset|memcmp)$/ { split($1, p, ":"); print p[2] }' "$TMPDIR/symbols" >"$TMPDIR/members"
    memory_flags=
    while read -r member; do
        (cd "$WORK/crabc-memory" && ar x "$CRABC_LIBC" "$member")
        memory_flags="$memory_flags -Zpre-link-arg=$WORK/crabc-memory/$member"
    done <"$TMPDIR/members"
    [ -n "$memory_flags" ]
}

crabc_backend() { # BACKEND
    (kernels x86-64 "$1" "x86-64-crabc-$1" "$memory_flags")
    (build_xsh "$1" crabc- "$memory_flags")
    for binary in "$KROOT/x86-64-crabc-$1/$TARGET/release/meta-isa-kernels" "$XROOT/crabc-$1/$TARGET/dist/xsh"; do
        nm "$binary" >"$TMPDIR/symbols.$1"
        grep -q ' __memcpy_fwd$' "$TMPDIR/symbols.$1" || { echo "$binary: not linked with Crabc's memcpy" >&2; exit 1; }
    done
}

build_crabc() {
    crabc_memory
    JOBS=$(((JOBS + 1) / 2))
    FORGE_CODEGEN_THREADS=$JOBS
    crabc_backend llvm &
    llvm=$!
    crabc_backend forge &
    forge=$!
    wait $llvm
    wait $forge
}

ablate() {
    printf 'kernel\tdisabled\tinstructions\n'
    for passes in none small_copy slice_cmp loop_vectorize memcpyopt heap2stack,heapfwd cse loop_loads carry_store promote licm; do
        (FORGE_OPT_DISABLE=$passes && export FORGE_OPT_DISABLE && kernels x86-64-v3 forge "ablate-$passes") >"$WORK/logs/ablate.log" 2>&1
        for name in $KERNELS; do
            count=$(rounds "$name")
            perf stat -x, -e instructions:u -o "$TMPDIR/stat" "$KROOT/ablate-$passes/$TARGET/release/meta-isa-kernels" "$name" "$count" >/dev/null
            instructions=$(awk -F, '/instructions/ { print $1 }' "$TMPDIR/stat")
            printf '%s\t%s\t%s\n' "$name" "$passes" "$instructions"
        done
    done
}

cargo_fixture() { # NAME SOURCE BACKEND
    copy=$WORK/fixtures/$1
    rm -rf "$copy" "$CROOT/$1-$3"
    mkdir -p "$copy"
    cp -R "$ROOT/$2/Cargo.toml" "$ROOT/$2/src" "$copy/"
    cp "$HERE/locks/$1.lock" "$copy/Cargo.lock"
    cd "$copy"
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Ctarget-cpu=x86-64"
    export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
    if [ "$3" = llvm ]; then
        cargo +$DEVELOP build --release --locked -j"$JOBS" --target $TARGET --target-dir "$CROOT/$1-$3"
    else
        FORGE_BACKEND=$(plugin_for "$3") "$FORGE" +$DEVELOP build --release --locked -j"$JOBS" --no-store --no-llvm-fallback --target $TARGET --target-dir "$CROOT/$1-$3"
    fi
}

program() { # NAME BACKEND OUT
    set -- "$1" "$2" "$3" -Copt-level=3 -Cpanic=abort -Cdebuginfo=0 --target $TARGET
    name=$1 backend=$2 out=$3
    shift 3
    [ "$backend" = llvm ] || set -- "$@" "-Zcodegen-backend=$(plugin_for "$backend")"
    rustc +$DEVELOP "$@" "$ROOT/bench/programs/$name.rs" -o "$out"
}

record() { # FIXTURE BACKEND PASS FILE
    sum=$(digest "$4")
    printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$sum" >>"$WORK/hashes.tsv"
}

programs() { for source in "$ROOT"/bench/programs/*.rs; do basename "$source" .rs; done; }
PROGRAMS=$(programs)

build() {
    : >"$WORK/hashes.tsv"
    for pass in 1 2; do
        for backend in $BACKENDS; do
            for cpu in x86-64 x86-64-v3; do
                (kernels $cpu $backend $cpu-$backend) >"$WORK/logs/kernels-$cpu-$backend.log" 2>&1
                record kernels-$cpu $backend $pass "$KROOT/$cpu-$backend/$TARGET/release/meta-isa-kernels"
            done
            mkdir -p "$PROOT/$backend"
            for name in $PROGRAMS; do
                program "$name" $backend "$PROOT/$backend/$name" >"$WORK/logs/program.log" 2>&1
                record "$name" $backend $pass "$PROOT/$backend/$name"
            done
            (cargo_fixture realworld bench/realworld $backend) >"$WORK/logs/realworld-$backend.log" 2>&1
            (cargo_fixture synbench bench/compile/synbench $backend) >"$WORK/logs/synbench-$backend.log" 2>&1
            for name in realworld synbench; do
                record $name $backend $pass "$CROOT/$name-$backend/$TARGET/release/$name"
            done
        done
    done
    printf 'fixture\tbackend\tsha256\trebuilt\n'
    awk -F'\t' '$3==1{first[$1 FS $2]=$4; order[++n]=$1 FS $2} $3==2{same[$1 FS $2]=(first[$1 FS $2]==$4)?"identical":"DIFFERS"} END{for(i=1;i<=n;i++){split(order[i],k,FS); printf "%s\t%s\t%s\t%s\n",k[1],k[2],first[order[i]],same[order[i]]}}' "$WORK/hashes.tsv"
}

build_kernels() {
    for cpu in x86-64 x86-64-v3; do
        for backend in $BACKENDS; do
            (kernels "$cpu" "$backend" "$cpu-$backend") >"$WORK/logs/kernels-$cpu-$backend.log" 2>&1 || {
                echo "kernels $cpu $backend failed; see $WORK/logs/kernels-$cpu-$backend.log" >&2
                return 1
            }
        done
    done
}

build_xsh() { # BACKEND [PREFIX RUSTFLAGS]
    cd "$WORK/src/xsh"
    backend=$1 crabc=${2:-}
    export XSH_SOURCE_REVISION=bd94e6f0365b196f1c9c794d255b0f2cdd250e51 CFLAGS_x86_64_unknown_linux_musl=-march=x86-64-v3
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Zlocation-detail=none -Zunstable-options -Cpanic=immediate-abort -Ctarget-cpu=x86-64-v3 -Ctarget-feature=+crt-static -Clink-arg=-Wl,--defsym=__isoc23_sscanf=sscanf -Clink-arg=-Wl,--defsym=__isoc23_strtol=strtol ${3:-}"
    set -- -Z build-std=std --profile dist --locked -j"$JOBS" --target $TARGET -p xsh --bin xsh --config profile.dist.strip=false --target-dir "$XROOT/$crabc$1"
    [ -n "$crabc" ] || set -- "$@" -p xsht --bin xsht
    if [ "$backend" = llvm ]; then
        cargo +$CONSUMER build "$@"
    else
        FORGE_BACKEND=$(consumer_plugin_for "$backend") "$FORGE" +$CONSUMER build "$@" --no-store --no-llvm-fallback
    fi
}

compile_cost() {
    printf 'program\tbackend\tinstructions\ttask_ms\tcodegen_crate_s\tllvm_passes_s\tfinish_codegen_s\n'
    for name in $PROGRAMS; do
        for backend in $BACKENDS; do
            set -- --target $TARGET -Copt-level=3 -Cpanic=abort -Cdebuginfo=0
            [ $backend = llvm ] || set -- "$@" "-Zcodegen-backend=$(plugin_for "$backend")"
            FORGE_TIME=1 perf stat -x, -e instructions:u,task-clock -o "$TMPDIR/cost" \
                rustc +$DEVELOP "$@" -Ztime-passes "$ROOT/bench/programs/$name.rs" -o "$TMPDIR/cost.bin" >"$TMPDIR/cost.log" 2>&1
            instructions=$(awk -F, '$3 ~ /^instructions/{print $1}' "$TMPDIR/cost")
            task=$(awk -F, '$3 ~ /^task-clock/{printf "%.1f", $1}' "$TMPDIR/cost")
            phases=$(awk '$1 == "time:" { sub(";", "", $2); s[$NF] += $2 } END { printf "%.3f\t%.3f\t%.3f", s["codegen_crate"], s["LLVM_passes"], s["finish_ongoing_codegen"] }' "$TMPDIR/cost.log")
            printf '%s\t%s\t%s\t%s\t%s\n' "$name" $backend "$instructions" "$task" "$phases"
        done
    done
}

shape_row() { # NAME BACKEND FILE
    objdump -h "$3" >"$TMPDIR/sections"
    text=$(awk '$2 == ".text" { print $3 }' "$TMPDIR/sections")
    objdump -d --no-show-raw-insn -M intel -j .text "$3" >"$TMPDIR/disassembly"
    counts=$(awk -F'\t' '/^ *[0-9a-f]+:/ { n++; if ($2 ~ /^v?mov/ && $2 ~ /\[r[sb]p/) { if ($2 ~ /^[a-z0-9]+ +[A-Z]+ PTR \[r[sb]p/) s++; else l++ } } END { printf "%d\t%d\t%d", n, l, s }' "$TMPDIR/disassembly")
    printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$((0x$text))" "$counts"
}

shape() {
    printf 'fixture\tbackend\ttext_bytes\tinstructions\tstack_loads\tstack_stores\n'
    for backend in $BACKENDS; do
        for cpu in x86-64 x86-64-v3; do shape_row kernels-$cpu $backend "$KROOT/$cpu-$backend/$TARGET/release/meta-isa-kernels"; done
        for name in $PROGRAMS; do shape_row "$name" $backend "$PROOT/$backend/$name"; done
        for name in realworld synbench; do shape_row $name $backend "$CROOT/$name-$backend/$TARGET/release/$name"; done
        for name in xsh xsht; do shape_row $name $backend "$XROOT/$backend/$TARGET/dist/$name"; done
    done
}

rounds() { # KERNEL: rounds that run for a few tens of milliseconds
    case ${1%_hand} in
        id_alloc | id_range | sha512 | chacha20 | boxed_churn | short_copy) echo 6000 ;;
        field51 | mul256 | newline_count | decimal_parse | varint_decode | siphash | checksum | checksum_unrolled) echo 20000 ;;
        *) echo 80000 ;;
    esac
}

one() { # SUITE NAME BACKEND: runs one sample, counters in $TMPDIR/stat, output in $TMPDIR/out.BACKEND
    suite=$1 name=$2 backend=$3
    count=$(rounds "$name")
    cd "$WORK/src/xsh/bench/stdlib-port"
    case $suite in
        kernels) set -- "$KROOT/x86-64-$backend/$TARGET/release/meta-isa-kernels" "$name" "$count" ;;
        kernels-v3) set -- "$KROOT/x86-64-v3-$backend/$TARGET/release/meta-isa-kernels" "$name" "$count" ;;
        kernels-crabc) set -- "$KROOT/x86-64-crabc-$backend/$TARGET/release/meta-isa-kernels" "$name" "$count" ;;
        programs) set -- "$PROOT/$backend/$name" ;;
        cargo)
            set -- "$CROOT/$name-$backend/$TARGET/release/$name"
            [ "$name" != synbench ] || set -- "$@" "$ROOT/crates/forge-x86_64/src/emit.rs" ;;
        xsh | xsh-held-out) set -- env XSH_PREPARED_CACHE=off "$XROOT/$backend/$TARGET/dist/xsh" "$name.xsh" ;;
        xsh-crabc) set -- env XSH_PREPARED_CACHE=off "$XROOT/crabc-$backend/$TARGET/dist/xsh" "$name.xsh" ;;
        frontend) set -- "$XROOT/$backend/$TARGET/dist/xsht" check "$WORK/src/xsh/dev/$name.xsh" ;;
    esac
    taskset -c "$CORE" perf stat -x, -e $EVENTS -o "$TMPDIR/stat" "$@" >"$TMPDIR/out.$backend" 2>"$TMPDIR/err" </dev/null
}

sample() { # SUITE NAME BACKEND PAIR
    one "$1" "$2" "$3"
    counters=$(awk -F, 'NF > 3 { printf "%s%s", s, $1; s = "\t" }' "$TMPDIR/stat")
    printf '%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$4" "$3" "$counters"
}

run() { # SUITE PAIRS
    case $1 in
        kernels | kernels-v3) names=$KERNELS ;;
        kernels-crabc) names=$KERNELS_MEMORY ;;
        programs) names=$PROGRAMS ;;
        cargo) names="realworld synbench" ;;
        xsh | xsh-crabc) names=$XSH_DEVELOPMENT ;;
        frontend) names="verify util_linux main" ;;
        xsh-held-out) names=$XSH_HELD_OUT ;;
        *) echo "unknown suite $1" >&2; exit 2 ;;
    esac
    printf 'suite\tname\tpair\tbackend\tinstructions\tcycles\tbranch_misses\tstore_forward_blocks\ttask_ms\n'
    ref=
    for backend in $BACKENDS; do [ -n "$ref" ] || ref=$backend; done
    for name in $names; do
        for backend in $BACKENDS; do
            one "$1" "$name" $backend
            [ "$backend" = "$ref" ] || cmp -s "$TMPDIR/out.$ref" "$TMPDIR/out.$backend" || { echo "$1 $name: $backend output differs from $ref" >&2; exit 1; }
        done
    done
    before=0 after=0
    perf-gate-ready >/dev/null 2>&1 || before=$?
    pair=1
    while [ $pair -le "$2" ]; do
        for name in $names; do
            if [ $((pair % 2)) = 1 ]; then order="$BACKENDS"; else order=$(for backend in $BACKENDS; do printf '%s ' "$backend"; done | awk '{ for (i = NF; i > 0; i--) printf "%s%s", $i, (i > 1 ? " " : "") }'); fi
            for backend in $order; do sample "$1" "$name" "$backend" "$pair"; done
        done
        pair=$((pair + 1))
    done
    perf-gate-ready >/dev/null 2>&1 || after=$?
    echo "$1: perf-gate-ready $before before, $after after" >&2
}

profile() { # SUITE PASSES: Mcycles per pass, one pass being every development workload once
    case $1 in xsh) prefix= ;; xsh-crabc) prefix=crabc- ;; *) echo "unknown suite $1" >&2; exit 2 ;; esac
    cd "$WORK/src/xsh/bench/stdlib-port"
    rm -f "$TMPDIR"/region.*
    pass=0
    while [ $pass -lt "$2" ]; do
        for name in $XSH_DEVELOPMENT; do
            for backend in llvm forge; do
                XSH_PREPARED_CACHE=off taskset -c "$CORE" perf record -q -e cycles:u -c 50021 -o "$TMPDIR/perf.data" -- "$XROOT/$prefix$backend/$TARGET/dist/xsh" "$name.xsh" >/dev/null 2>&1 </dev/null
                perf script -i "$TMPDIR/perf.data" -F ip,sym >>"$TMPDIR/region.$backend" 2>/dev/null
            done
        done
        pass=$((pass + 1))
    done
    awk -v passes="$2" -v period=50021 -f "$HERE/regions.awk" "$TMPDIR/region.llvm" "$TMPDIR/region.forge"
}

# FILE: medians and pairwise median ratios of runs with more than two backends.
# BACKENDS lists them in the order to report pairs.
summarize_arms() { # FILE
    awk -F'\t' -v backs="$BACKENDS" '
    function median(a, n,   i, j, t) { for (i = 2; i <= n; i++) { t = a[i]; for (j = i - 1; j > 0 && a[j] > t; j--) a[j + 1] = a[j]; a[j + 1] = t }
        return n % 2 ? a[(n + 1) / 2] : (a[n / 2] + a[n / 2 + 1]) / 2 }
    BEGIN { srand(1); nb = split(backs, B, " "); print "suite\tname\tpairs\treference\tcandidate\tref_instructions\tcand_instructions\tinstruction_ratio\tref_cycles\tcand_cycles\tcycle_ratio\tci_low\tci_high" }
    FNR == 1 { next }
    { k = $1 FS $2; if (!(k in seen)) { seen[k] = 1; order[++names] = k } if ($3 > pairs[k]) pairs[k] = $3; for (c = 5; c <= 8; c++) v[k, $4, c, $3] = $c }
    END { for (x = 1; x <= names; x++) { k = order[x]; n = pairs[k]
        for (bi = 1; bi <= nb; bi++) { b = B[bi]; for (c = 5; c <= 8; c++) { for (i = 1; i <= n; i++) a[i] = v[k, b, c, i]; med[bi, c] = median(a, n) } }
        for (ri = 1; ri <= nb; ri++) for (ci = ri + 1; ci <= nb; ci++) { r = B[ri]; c = B[ci]
            for (i = 1; i <= n; i++) { rr[i] = v[k, c, 6, i] / v[k, r, 6, i]; a[i] = rr[i] } mid = median(a, n)
            for (b = 1; b <= 1000; b++) { for (i = 1; i <= n; i++) boot[i] = rr[int(rand() * n) + 1]; bm[b] = median(boot, n) } median(bm, 1000)
            printf "%s\t%d\t%s\t%s\t%.0f\t%.0f\t%.3f\t%.0f\t%.0f\t%.3f\t%.3f\t%.3f\n", k, n, r, c, med[ri, 5], med[ci, 5], med[ci, 5] / med[ri, 5], med[ri, 6], med[ci, 6], mid, bm[25], bm[976] } } }' "$1"
}

summarize() { # FILE
    awk -F'\t' '
    function median(a, n,   i, j, t) { for (i = 2; i <= n; i++) { t = a[i]; for (j = i - 1; j > 0 && a[j] > t; j--) a[j + 1] = a[j]; a[j + 1] = t }
        return n % 2 ? a[(n + 1) / 2] : (a[n / 2] + a[n / 2 + 1]) / 2 }
    BEGIN { srand(1); print "suite\tname\tpairs\tllvm_instructions\tforge_instructions\tinstruction_ratio\tllvm_cycles\tforge_cycles\tcycle_ratio\tci_low\tci_high\tllvm_branch_misses\tforge_branch_misses\tllvm_store_forward_blocks\tforge_store_forward_blocks" }
    FNR == 1 { next }
    { k = $1 FS $2; if (!(k in seen)) { seen[k] = 1; order[++names] = k } if ($3 > pairs[k]) pairs[k] = $3; for (c = 5; c <= 8; c++) v[k, $4, c, $3] = $c }
    END { for (x = 1; x <= names; x++) { k = order[x]; n = pairs[k]
        for (c = 5; c <= 8; c++) { for (i = 1; i <= n; i++) a[i] = v[k, "llvm", c, i]; l[c] = median(a, n); for (i = 1; i <= n; i++) a[i] = v[k, "forge", c, i]; f[c] = median(a, n) }
        for (i = 1; i <= n; i++) { r[i] = v[k, "forge", 6, i] / v[k, "llvm", 6, i]; a[i] = r[i] } mid = median(a, n)
        for (b = 1; b <= 1000; b++) { for (i = 1; i <= n; i++) a[i] = r[int(rand() * n) + 1]; boot[b] = median(a, n) } median(boot, 1000)
        printf "%s\t%d\t%.0f\t%.0f\t%.3f\t%.0f\t%.0f\t%.3f\t%.3f\t%.3f\t%.0f\t%.0f\t%.0f\t%.0f\n", k, n, l[5], f[5], f[5] / l[5], l[6], f[6], mid, boot[25], boot[976], l[7], f[7], l[8], f[8] } }' "$1"
}

command=${1:-help}
[ $# = 0 ] || shift
case $command in
    snapshots | toolchain | manifest | build | ablate | shape) "$command" ;;
    build-kernels) build_kernels ;;
    build-xsh) for backend in $BACKENDS; do build_xsh "$backend" || exit 1; done ;;
    build-crabc) build_crabc ;;
    compile-cost) compile_cost ;;
    run) run "$1" "$2" ;;
    summarize) summarize "$1" ;;
    summarize-arms) summarize_arms "$1" ;;
    profile) profile "$1" "$2" ;;
    *) sed -n '2,/^set -eu/{/^set -eu/d;s/^# \{0,1\}//p;}' "$0" ;;
esac
