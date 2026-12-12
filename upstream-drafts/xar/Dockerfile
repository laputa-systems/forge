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
RUN rustup target add --toolchain nightly-2026-11-13 aarch64-unknown-linux-musl
WORKDIR /t
COPY <<'EOF' Cargo.toml
[package]
name = "t"
edition = "2024"
EOF
COPY <<'EOF' src/lib.rs
use core::arch::aarch64::{uint64x2_t, vxarq_u64};
#[target_feature(enable = "sha3")]
pub fn xar(a: uint64x2_t, b: uint64x2_t) -> uint64x2_t {
    vxarq_u64::<63>(a, b)
}
EOF
RUN forge build --release --no-llvm-fallback --target aarch64-unknown-linux-musl
