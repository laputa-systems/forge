#!/bin/sh
# Builds one Linux release archive in the pinned Alpine image: the musl host
# scripts/release/buildlib.sh needs, in a copy of the checkout owned by the
# container's root.
#
# Usage: scripts/release/build-in-alpine.sh TARGET OUT_DIR IMAGE [RUSTUP_DIR]
#   IMAGE      the Alpine image, pinned by digest
#   RUSTUP_DIR a directory that holds the container's rustup home between runs, so the
#              pinned nightly is installed once; created when it is missing
#
# Run from the repository root. buildlib.sh still checks the channel manifest
# against sources.lock.json and the rustc commit on every run.
set -eu

if [ $# -lt 3 ] || [ $# -gt 4 ]; then
    echo "usage: $0 TARGET OUT_DIR IMAGE [RUSTUP_DIR]" >&2
    exit 2
fi
target=$1
out=$2
image=$3
rustup_dir=${4:-}

mkdir -p "$out"
arch=${target%%-*}
host=$(uname -m)
case "$target" in
    x86_64-unknown-linux-musl|aarch64-unknown-linux-musl) test "$arch" = "$host" ;;
    *) echo "unsupported native runtime target: $target" >&2; exit 2 ;;
esac
tests/run_crabc_abort.sh
source=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:?}}/crabc.XXXXXXXX")
revision=$(cat setup/crabc.commit)
git -C "$source" init -q
git -C "$source" fetch --depth=1 https://github.com/joshuarli/crabc.git "$revision"
git -C "$source" checkout -q --detach FETCH_HEAD
actual=$(git -C "$source" rev-parse HEAD)
test "$actual" = "$revision"
if [ "$arch" = aarch64 ]; then
    CRABC_AARCH64_CORE_IMAGE=$(cd "$source" && ./scripts/dev-x86_64.sh ci-image)
    export CRABC_AARCH64_CORE_IMAGE
else
    # Crabc verifies the OCI manifest digest, which the classic store drops.
    if [ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] && ! docker info --format '{{.DriverStatus}}' | grep -Fq io.containerd.snapshotter; then
        { cat /etc/docker/daemon.json 2>/dev/null || echo '{}'; } | jq '.features["containerd-snapshotter"] = true' > "$source/daemon.json"
        sudo install -m 644 "$source/daemon.json" /etc/docker/daemon.json
        sudo systemctl restart docker
    fi
    (cd "$source" && ./scripts/dev-x86_64.sh ci-image)
fi
(
    cd "$source"
    product=.work/$arch/product
    mkdir -p "$product/licenses"
    git rev-parse HEAD >"$product/commit"
    scripts/lanes/rust-check.sh cargo fetch --locked
    scripts/lanes/rust-check.sh python3 -B crabc-allocator/check_static.py --output "$product/sysroot"
    scripts/lanes/rust-check.sh python3 -B unwinder/build.py --output "$product/unwind"
    scripts/lanes/rust-check.sh python3 -B crabc-allocator/check_static.py --output ".work/$arch/repeat/sysroot"
    scripts/lanes/rust-check.sh python3 -B unwinder/build.py --output ".work/$arch/repeat/unwind"
    diff -r "$product/sysroot" ".work/$arch/repeat/sysroot"
    cmp "$product/unwind/libcrabc-unwind.a" ".work/$arch/repeat/unwind/libcrabc-unwind.a"
    cp LICENSE-* "$product/licenses/"
    cp crabc-allocator/LICENSE "$product/licenses/allocator"
    for dep in gimli unwinding; do
        cp .work/"$arch"/unwinder-source-inputs/*/"$dep"-*/LICENSE-MIT "$product/licenses/$dep"
    done
)
set -- -v "$PWD:/checkout:ro" -v "$PWD/$out:/out" -v "$source/.work/$arch/product:/crabc:ro" -e CRABC=/crabc
if [ -n "$rustup_dir" ]; then
    mkdir -p "$rustup_dir"
    set -- "$@" -v "$rustup_dir:/root/.rustup"
fi
status=0
docker run --rm "$@" "$image" \
    sh -c 'cp -R /checkout /src && sh /src/scripts/release/buildlib.sh "$1" /out' sh "$target" || status=$?
# The container wrote as root: hand the files back, so the runner can cache and upload them.
uid=$(id -u)
gid=$(id -g)
owner=$uid:$gid
sudo chown -R "$owner" "$out"
if [ -n "$rustup_dir" ]; then
    sudo chown -R "$owner" "$rustup_dir"
fi
if [ "$status" -ne 0 ]; then exit "$status"; fi
installed="$source/.work/$arch/installed"
mkdir "$installed"
tar -xJf "$out"/forge-*-"$target".tar.xz -C "$installed" --strip-components=1
cmp setup/crabc.commit "$installed/runtime/crabc.commit"
(
    cd "$installed"
    sha256sum -c runtime/SHA256SUMS
    for profile in crabc-abort crabc-unwind; do
        (cd "runtime/$profile" && sha256sum -c SHA256SUMS)
    done
)
cd "$source"
base=/workspace/.work/$arch
runtime=$base/installed/runtime/crabc-unwind
scripts/lanes/rust-check.sh env FORGE_NO_LLVM_FALLBACK=1 xsh unwinder/static_recovery.xsh -- \
    "$base/product/sysroot" "$runtime/crabc/libcrabc-unwind.a" "$base/recovery" \
    "--rustc-arg=--sysroot=$runtime" "--rustc-arg=-Zcodegen-backend=$base/installed/lib/librustc_codegen_forge.so"
