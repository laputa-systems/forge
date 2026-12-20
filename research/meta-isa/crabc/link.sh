#!/bin/sh
# Link-time check: bind manifest facts to exact provider bytes and metadata,
# then invoke the linker only when the provider contract is accepted.
set -eu

fail() {
    echo "link check failed: $*" >&2
    exit 1
}

[ "$#" -eq 4 ] || {
    echo "usage: link.sh MANIFEST PROVIDER.o CONSUMER.o OUTPUT" >&2
    exit 2
}
manifest=$1
provider=$2
consumer=$3
output=$4

[ -f "$manifest" ] || fail "manifest missing: $manifest"
[ -f "$provider" ] || fail "provider object missing: $provider"
[ -f "$consumer" ] || fail "consumer object missing: $consumer"

provider_name=
version=
copy_extent=
provider_sha256=
while IFS= read -r line || [ -n "$line" ]; do
    case $line in
        ''|'#'*) continue ;;
        provider=*)
            [ -z "$provider_name" ] || fail "duplicate provider in manifest"
            provider_name=${line#provider=}
            ;;
        version=*)
            [ -z "$version" ] || fail "duplicate version in manifest"
            version=${line#version=}
            ;;
        copy_extent=*)
            [ -z "$copy_extent" ] || fail "duplicate copy_extent in manifest"
            copy_extent=${line#copy_extent=}
            ;;
        provider_sha256=*)
            [ -z "$provider_sha256" ] || fail "duplicate provider_sha256 in manifest"
            provider_sha256=${line#provider_sha256=}
            ;;
        *) fail "unexpected manifest line: $line" ;;
    esac
done < "$manifest"

[ -n "$provider_name" ] || fail "manifest has no provider"
[ -n "$version" ] || fail "manifest has no version"
[ -n "$copy_extent" ] || fail "manifest has no copy_extent"
[ -n "$provider_sha256" ] || fail "manifest has no provider_sha256"
case $copy_extent in
    ''|*[!0-9]*) fail "manifest copy_extent is not a number: $copy_extent" ;;
esac
[ "$version" = "crabc.copy.v1" ] || fail "unsupported contract version: $version"
[ "$copy_extent" -eq 16 ] || fail "manifest copy_extent $copy_extent is not the consumer's exact extent 16"

actual_sha256=$(sha256sum "$provider" | awk '{print $1}')
[ "$actual_sha256" = "$provider_sha256" ] ||
    fail "provider bytes do not match manifest sha256: got $actual_sha256, want $provider_sha256"

tmpdir=${TMPDIR:-/tmp}
section="$tmpdir/provider-contract.$$.bin"
trap 'rm -f "$section"' EXIT
trap 'exit 1' HUP INT TERM
objcopy -O binary --only-section=.provider.contract "$provider" "$section" >/dev/null 2>&1 ||
    fail "provider has no .provider.contract section"
[ -s "$section" ] || fail "provider contract section is empty"

actual_name=
actual_version=
actual_extent=
lines=0
while IFS= read -r line || [ -n "$line" ]; do
    lines=$((lines + 1))
    case $line in
        provider=*)
            [ -z "$actual_name" ] || fail "duplicate provider in provider contract"
            actual_name=${line#provider=}
            ;;
        version=*)
            [ -z "$actual_version" ] || fail "duplicate version in provider contract"
            actual_version=${line#version=}
            ;;
        copy_extent=*)
            [ -z "$actual_extent" ] || fail "duplicate copy_extent in provider contract"
            actual_extent=${line#copy_extent=}
            ;;
        '') ;;
        *) fail "unexpected provider contract line: $line" ;;
    esac
done < "$section"
[ "$lines" -eq 3 ] || fail "provider contract section has $lines lines, expected 3"
[ "$actual_name" = "$provider_name" ] ||
    fail "provider name mismatch: '$actual_name' != '$provider_name'"
[ "$actual_version" = "$version" ] ||
    fail "provider version mismatch: '$actual_version' != '$version'"
[ "$actual_extent" = "$copy_extent" ] ||
    fail "provider copy_extent mismatch: '$actual_extent' != '$copy_extent'"

cc "$consumer" "$provider" -o "$output" || fail "linker failed"
