# syntax=docker/dockerfile:1
FROM rust@sha256:6757e19ce30d85d3a0bcbdcbdd629812e31e1ccc6e19a996e04a30777df51a8a
ARG REPOSITORY=0xtlt/forge
ARG REVISION=bf7c762ccf77766e72b712ba4e875b5817651c0f
ADD https://codeload.github.com/${REPOSITORY}/tar.gz/${REVISION} /forge.tar.gz
WORKDIR /forge
SHELL ["/bin/bash", "-euo", "pipefail", "-c"]
RUN tar xf /forge.tar.gz --strip-components=1 \
 && cargo build --release --locked -p rustc_codegen_forge
RUN <<'SH'
test "$(uname -m)" = aarch64
cat /etc/debian_version
uname -sr
rustc -Vv
"$(gcc -print-prog-name=as)" --version | sed -n '1p'
cat >/tmp/labels.rs <<'RS'
fn main() {
    let mut n = std::hint::black_box(5u64);
    unsafe {
        std::arch::asm!(
            "b 3 f",
            "2:",
            "sub {n}, {n}, #1",
            "3:",
            "cbnz {n}, 2 b",
            n = inout(reg) n,
        );
    }
    println!("{n}");
}
RS
rustc -Copt-level=2 /tmp/labels.rs -o /tmp/llvm
test "$(/tmp/llvm)" = 0
echo 'LLVM output: 0'
CC_aarch64_unknown_linux_gnu=/usr/bin/gcc rustc -Copt-level=2 \
  "-Zcodegen-backend=$PWD/target/release/librustc_codegen_forge.so" /tmp/labels.rs -o /tmp/forge-test
test "$(/tmp/forge-test)" = 0
echo 'Forge output: 0'
SH
