# syntax=docker/dockerfile:1
FROM rust:1-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578
RUN rustup toolchain install nightly-2026-11-13 --profile minimal \
      --component rustc-dev,rust-src,llvm-tools
ARG FORGE=0xtlt/forge/tar.gz/9e2ba9060ff6be09ac686a755f630f339b52504b
ADD https://codeload.github.com/${FORGE} /forge.tar.gz
RUN mkdir /forge && tar -xzf /forge.tar.gz -C /forge --strip-components=1 \
 && cd /forge && cargo build --release -p rustc_codegen_forge -p forge-tool \
 && target/release/forge setup --no-download
ENV PATH=/root/.forge/bin:$PATH
WORKDIR /t
COPY --chmod=755 <<'EOF' /usr/local/bin/cc-g
#!/bin/sh
exec cc -g "$@"
EOF
COPY <<'EOF' Cargo.toml
[package]
name = "t"
edition = "2024"
EOF
COPY <<'EOF' src/main.rs
#[inline(never)]
fn sp() -> usize {
    let sp: usize;
    unsafe { std::arch::asm!("mov {}, rsp", out(reg) sp) };
    sp
}
fn main() {
    assert_ne!(sp(), 0);
}
EOF
RUN CC=cc-g forge build --release --no-llvm-fallback && target/release/t
