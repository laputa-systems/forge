#!/bin/sh
# MT2 executable control for the Arm MTE comparator (emulator only).
#
# Boots a pinned Linux/AArch64 kernel under
#   qemu-system-aarch64 -machine virt,mte=on -cpu max -accel tcg
# with a minimal initramfs holding static AArch64 binaries: the Linux
# tools/testing/selftests/arm64/mte controls and the tagged-allocation probe in
# probe.c. guest-init.c prints one RESULT line per test with the raw wait
# status; this script prints pass/fail per test and records exit codes in
# $WORK/results.txt and the raw console in $WORK/guest.log.
#
# Everything is EMULATOR-ONLY evidence (qemu-system-aarch64 TCG). It is a
# comparator for x86 MTT and does not qualify x86 MTT or physical MTE hardware.
#
# Pinned downloads (verified by SHA-256 on every run, no unpinned inputs):
#   Linux 7.3.10       cdn.kernel.org            42d0e97a7573f377b98f372b69a71c4e7551c9694937917134f076d4961030a1
#   musl 1.2.6         musl.libc.org             d585fd3b613c66151fc3249e8ed44f77020cb5e6c1e635a616d3f9f82460512a
#   LLVM 23.1.8        github.com/llvm/llvm-project 3c29e3e3f31b01df916fabbbf3590bb1901e6e88f96daa1891f9722a33916433
# The LLVM tarball only supplies compiler-rt builtins for AArch64 (the host
# clang has no AArch64 compiler-rt, and musl printf needs the long-double
# helpers). Scratch and builds stay in .work/tmp/memory-tagging-system of this
# worktree. Host tools required: curl, clang, llvm-ar, llvm-ranlib, cmake,
# ninja, make, tar, xz, cpio, gzip, sha256sum, rg, qemu-system-aarch64.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH='' cd -- "$here/../.." && pwd)
work=${WORK:-$root/.work/tmp/memory-tagging-system}
jobs=${JOBS:-$(nproc 2>/dev/null || echo 4)}
nice=${NICE:-nice -n 10}
qemu_timeout=${QEMU_TIMEOUT:-3600}

kernel_version=7.3.10
kernel_tar=linux-$kernel_version.tar.xz
kernel_url=https://cdn.kernel.org/pub/linux/kernel/v7.x/$kernel_tar
kernel_sha=42d0e97a7573f377b98f372b69a71c4e7551c9694937917134f076d4961030a1

musl_version=1.2.6
musl_tar=musl-$musl_version.tar.gz
musl_url=https://musl.libc.org/releases/$musl_tar
musl_sha=d585fd3b613c66151fc3249e8ed44f77020cb5e6c1e635a616d3f9f82460512a

llvm_version=23.1.8
llvm_tar=llvm-project-$llvm_version.src.tar.xz
llvm_url=https://github.com/llvm/llvm-project/releases/download/llvmorg-$llvm_version/$llvm_tar
llvm_sha=3c29e3e3f31b01df916fabbbf3590bb1901e6e88f96daa1891f9722a33916433

log() { printf '[mt2] %s\n' "$*"; }
die() { printf '[mt2] ERROR: %s\n' "$*" >&2; exit 1; }

for tool in curl clang llvm-ar llvm-ranlib cmake ninja make tar xz cpio gzip \
            sha256sum rg qemu-system-aarch64; do
    command -v "$tool" >/dev/null 2>&1 || die "missing host tool: $tool"
done
[ "$(uname -m)" = x86_64 ] || log "note: host is $(uname -m), not x86_64"

mkdir -p "$work/dl" "$work/bin"
dl=$work/dl

fetch() {
    url=$1
    file=$2
    sha=$3
    if [ ! -f "$file" ]; then
        log "fetch $(basename "$file")"
        curl -fLsS --retry 2 --max-time 1800 "$url" -o "$file.part"
        mv "$file.part" "$file"
    fi
    got=$(sha256sum "$file" | cut -d' ' -f1)
    [ "$got" = "$sha" ] || die "SHA-256 mismatch for $file: got $got expected $sha"
    log "pinned $(basename "$file") sha256=$got"
}

fetch "$kernel_url" "$dl/$kernel_tar" "$kernel_sha"
fetch "$musl_url" "$dl/$musl_tar" "$musl_sha"
fetch "$llvm_url" "$dl/$llvm_tar" "$llvm_sha"

# 1. AArch64 musl sysroot (headers, libc.a, crt files) from the pinned release.
sysroot=$work/sysroot
if [ ! -f "$sysroot/usr/lib/libc.a" ]; then
    log "building musl $musl_version for aarch64-linux-musl"
    tar xf "$dl/$musl_tar" -C "$dl"
    rm -rf "$work/musl-out"
    (
        cd "$dl/musl-$musl_version"
        CC="clang --target=aarch64-linux-musl -fuse-ld=lld" AR=llvm-ar RANLIB=llvm-ranlib \
            ./configure --target=aarch64-linux-musl --prefix="$work/musl-out" --disable-shared \
            >"$work/musl-configure.log" 2>&1
        $nice make -j"$jobs" >"$work/musl-build.log" 2>&1
        $nice make install >>"$work/musl-build.log" 2>&1
    )
    mkdir -p "$sysroot/usr"
    rm -rf "$sysroot/usr/include" "$sysroot/usr/lib"
    cp -a "$work/musl-out/include" "$sysroot/usr/include"
    cp -a "$work/musl-out/lib" "$sysroot/usr/lib"
fi
[ -f "$sysroot/usr/lib/libc.a" ] || die "musl sysroot incomplete"
[ -f "$sysroot/usr/lib/crt1.o" ] || die "musl sysroot has no crt1.o"

# 2. AArch64 compiler-rt builtins from the pinned LLVM source tarball.
if [ ! -f "$sysroot/usr/lib/libclang_rt.builtins.a" ]; then
    log "building compiler-rt builtins for aarch64-linux-musl (LLVM $llvm_version)"
    tar xf "$dl/$llvm_tar" -C "$dl" \
        llvm-project-$llvm_version.src/compiler-rt \
        llvm-project-$llvm_version.src/cmake \
        llvm-project-$llvm_version.src/third-party/siphash
    rm -rf "$work/crt-build"
    $nice cmake -S "$dl/llvm-project-$llvm_version.src/compiler-rt/lib/builtins" \
        -B "$work/crt-build" -G Ninja \
        -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ \
        -DCMAKE_C_COMPILER_TARGET=aarch64-linux-musl \
        -DCMAKE_CXX_COMPILER_TARGET=aarch64-linux-musl \
        -DCMAKE_ASM_COMPILER_TARGET=aarch64-linux-musl \
        -DCMAKE_AR=$(command -v llvm-ar) -DCMAKE_RANLIB=$(command -v llvm-ranlib) \
        -DCOMPILER_RT_DEFAULT_TARGET_ONLY=ON -DCOMPILER_RT_BAREMETAL_BUILD=ON \
        -DLLVM_CONFIG_PATH=$(command -v llvm-config || echo /nonexistent) \
        -DCMAKE_BUILD_TYPE=Release >"$work/crt-cmake.log" 2>&1 \
        || die "compiler-rt configure failed, see $work/crt-cmake.log"
    $nice ninja -C "$work/crt-build" -j"$jobs" >"$work/crt-build.log" 2>&1 \
        || die "compiler-rt build failed, see $work/crt-build.log"
    cp "$work/crt-build/lib/linux/libclang_rt.builtins-aarch64.a" \
        "$sysroot/usr/lib/libclang_rt.builtins.a"
fi

# 3. Pinned Linux kernel with the arm64 MTE kselftests in its source tree.
src=$dl/linux-$kernel_version
kbuild=$work/kbuild
if [ ! -f "$kbuild/arch/arm64/boot/Image" ]; then
    log "building Linux $kernel_version Image (LLVM=1 ARCH=arm64 defconfig)"
    [ -d "$src" ] || tar xf "$dl/$kernel_tar" -C "$dl"
    mkdir -p "$kbuild"
    $nice make -C "$src" LLVM=1 ARCH=arm64 O="$kbuild" defconfig \
        >"$work/kbuild-defconfig.log" 2>&1
    rg -q '^CONFIG_ARM64_MTE=y$' "$kbuild/.config" \
        || die "defconfig lacks CONFIG_ARM64_MTE=y"
    $nice make -C "$src" LLVM=1 ARCH=arm64 O="$kbuild" -j"$jobs" \
        Image modules_prepare >"$work/kbuild-build.log" 2>&1 \
        || die "kernel build failed, see $work/kbuild-build.log"
fi
[ -f "$kbuild/arch/arm64/boot/Image" ] || die "kernel Image missing"

# Exported UAPI headers for the MTE selftests. headers_install generates the
# tree under $kbuild/usr/include and then copies it with rsync, which is not
# installed on this host; the generated tree is complete before that copy, so
# the rsync step is allowed to fail and KHDR_INCLUDES points at it.
if [ ! -f "$kbuild/usr/include/asm/hwcap.h" ]; then
    log "generating exported UAPI headers"
    $nice make -C "$src" LLVM=1 ARCH=arm64 O="$kbuild" headers_install \
        INSTALL_HDR_PATH="$work/kheaders" >"$work/kheaders.log" 2>&1 || true
fi
[ -f "$kbuild/usr/include/asm/hwcap.h" ] || die "UAPI headers were not generated"
[ -f "$kbuild/usr/include/linux/prctl.h" ] || die "UAPI prctl.h was not generated"

# 4. Static AArch64 binaries: Linux arm64 MTE selftests and the probe.
export AARCH64_SYSROOT=$sysroot
log "building tools/testing/selftests/arm64/mte for aarch64 (static)"
rm -rf "$work/selftests-out"
# musl 1.2.6's sys/prctl.h predates PR_MTE_STORE_ONLY (1UL << 19), which the
# kernel 7.3 uapi defines and mte_common_util.c uses for HWCAP3_MTE_STORE_ONLY.
$nice make -C "$src/tools/testing/selftests/arm64" ARCH=arm64 LLVM=1 \
    ARM64_SUBTARGETS=mte CC="$here/aarch64-musl-cc" LDFLAGS="-pthread" \
    USERCFLAGS="-DPR_MTE_STORE_ONLY='(1UL<<19)'" \
    KHDR_INCLUDES="-isystem $kbuild/usr/include" OUTPUT="$work/selftests-out" \
    >"$work/selftests-build.log" 2>&1 \
    || die "MTE selftest build failed, see $work/selftests-build.log"

log "building probe (MT1) and guest init for aarch64 (static)"
$nice "$here/aarch64-musl-cc" -march=armv8.5-a+memtag -O2 -Wall -Wextra \
    "$here/probe.c" -o "$work/bin/probe"
$nice "$here/aarch64-musl-cc" -O2 -Wall -Wextra \
    "$here/guest-init.c" -o "$work/bin/init"

# 5. Minimal initramfs: init, probe, MTE selftests and the test list.
log "assembling initramfs"
rm -rf "$work/initramfs"
mkdir -p "$work/initramfs/bin"
cp "$work/bin/init" "$work/initramfs/init"
cp "$work/bin/probe" "$work/initramfs/bin/probe"
cp "$work/selftests-out/mte/check_"* "$work/initramfs/bin/"
cat >"$work/initramfs/tests.list" <<'EOF'
probe /bin/probe 300
check_prctl /bin/check_prctl 300
check_tags_inclusion /bin/check_tags_inclusion 600
check_child_memory /bin/check_child_memory 600
check_user_mem /bin/check_user_mem 600
check_gcr_el1_cswitch /bin/check_gcr_el1_cswitch 1200
check_ksm_options /bin/check_ksm_options 600
check_hugetlb_options /bin/check_hugetlb_options 600
check_mmap_options /bin/check_mmap_options 900
check_buffer_fill /bin/check_buffer_fill 1800
EOF
(
    cd "$work/initramfs"
    # shellcheck disable=SC2046
    printf '%s\n' . init tests.list bin bin/probe \
        $(cd bin && ls check_* | sed 's|^|bin/|') | cpio -o -H newc --quiet
) | gzip -9 >"$work/initramfs.cpio.gz"
[ -s "$work/initramfs.cpio.gz" ] || die "initramfs was not created"

# Bind this run's receipt to the exact artifacts it booted.
(cd "$work" && sha256sum "$kbuild/arch/arm64/boot/Image" initramfs.cpio.gz bin/probe) | tee "$work/artifacts.sha256"

# 6. Boot the guest. Machine virt with mte=on, cpu max, TCG only.
log "booting qemu-system-aarch64 -machine virt,mte=on -cpu max -accel tcg"
qemu-system-aarch64 \
    -machine virt,mte=on -cpu max -accel tcg \
    -m 512 -smp 1 -display none -monitor none -serial stdio -no-reboot \
    -kernel "$kbuild/arch/arm64/boot/Image" \
    -initrd "$work/initramfs.cpio.gz" \
    -append "console=ttyAMA0 panic=-1 loglevel=7" \
    >"$work/guest.log" 2>&1 &
qemu_pid=$!
# Bounded wait on the guest process; guest-init.c powers the machine off after
# the last test, which makes qemu exit.
waited=0
while kill -0 "$qemu_pid" 2>/dev/null; do
    if [ "$waited" -ge "$qemu_timeout" ]; then
        kill "$qemu_pid" 2>/dev/null || true
        die "guest did not finish within ${qemu_timeout}s; see $work/guest.log"
    fi
    sleep 5
    waited=$((waited + 5))
done
wait "$qemu_pid" || true

# The console log contains raw bytes from early boot and CRLF line endings
# from the serial console; keep a printable, LF-only copy for parsing.
LC_ALL=C tr -cd '\11\12\40-\176' <"$work/guest.log" >"$work/guest.txt"

rg -q '^GUEST-DONE ' "$work/guest.txt" \
    || die "guest did not reach GUEST-DONE; see $work/guest.log"

: >"$work/results.txt"
# Accept only the exact inventory in tests.list: one RESULT per test, no unknown
# or duplicate labels, one kselftest Totals record per check_* test with no
# failures or errors, the probe's completion record, and only the skips
# classified below.
expected_skips() {
    case $1 in
        check_prctl) echo 3 ;;          # HWCAP3_MTE_STORE_ONLY absent in qemu 11.1.4 -cpu max
        check_mmap_options) echo 36 ;;  # HWCAP3_MTE_FAR absent in qemu 11.1.4 -cpu max
        *) echo 0 ;;
    esac
}
pass=0
fail=0
totals=
seen=
while IFS= read -r line; do
    case $line in
        "# Totals: "*)
            [ -z "$totals" ] || die "two kselftest Totals records before one RESULT: $line"
            totals=$line
            ;;
        "RESULT "*)
            set -- $line
            label=$2
            exit_code=${3#exit=}
            sig_code=${4#sig=}
            case " $seen " in *" $label "*) die "duplicate result for $label" ;; esac
            seen="$seen $label"
            status=PASS
            [ "$exit_code" = 0 ] && [ "$sig_code" = 0 ] || status=FAIL
            case $label in
                check_*)
                    [ -n "$totals" ] || die "$label reported no kselftest Totals record"
                    set -- $totals
                    t_fail=${4#fail:} t_xpass=${6#xpass:} t_skip=${7#skip:} t_error=${8#error:}
                    want_skip=$(expected_skips "$label")
                    if [ "$t_fail" != 0 ] || [ "$t_xpass" != 0 ] || [ "$t_error" != 0 ] || [ "$t_skip" != "$want_skip" ]; then
                        printf '%s: unexpected totals (want skip:%s): %s\n' "$label" "$want_skip" "$totals" >&2
                        status=FAIL
                    fi
                    ;;
                probe)
                    rg -qx 'probe: PROBE-DONE pass=14 fail=0 skip=0' "$work/guest.txt" || status=FAIL
                    ;;
            esac
            totals=
            if [ "$status" = PASS ]; then pass=$((pass + 1)); else fail=$((fail + 1)); fi
            printf '%s %s exit=%s sig=%s\n' "$status" "$label" "$exit_code" "$sig_code" \
                | tee -a "$work/results.txt"
            ;;
    esac
done <"$work/guest.txt"

expected=$(awk '{ print $1 }' "$work/initramfs/tests.list" | sort)
reported=$(printf '%s\n' $seen | sort)
[ "$reported" = "$expected" ] || die "guest results ($(echo $reported)) do not match tests.list ($(echo $expected))"
count=$(printf '%s\n' "$expected" | wc -l | tr -d ' ')
rg -qx "GUEST-DONE tests=$count nonzero=[0-9]+" "$work/guest.txt" || die "GUEST-DONE does not report $count tests"

log "guest $(rg -m1 '^init: /proc/version: ' "$work/guest.txt" | cut -c1-100 || true)"
rg -m1 '^probe: AT_HWCAP2=' "$work/guest.txt" || true
rg -m1 '^probe: PROBE-DONE ' "$work/guest.txt" || true
rg '^# Totals: ' "$work/guest.txt" || true
log "EMULATOR-ONLY: qemu-system-aarch64 TCG guest; Arm MTE is a comparator and does not qualify x86 MTT"
log "SUMMARY tests=$((pass + fail)) pass=$pass fail=$fail expected=$count"
[ "$fail" -eq 0 ] || exit 1
