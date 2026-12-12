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
COPY <<'EOF' Cargo.toml
[package]
name = "t"
edition = "2024"
EOF
COPY <<'EOF' src/main.rs
use std::hint::black_box;

// Address of a local below the caller's whole frame.
#[inline(never)]
fn sp() -> usize {
    let here = 0u8;
    black_box(&here as *const u8 as usize)
}

macro_rules! x8 { ($($t:tt)*) => { $($t)* $($t)* $($t)* $($t)* $($t)* $($t)* $($t)* $($t)* } }

// 8 * 8 * 10 = 640 scopes, each with its own 64-byte array.
#[inline(never)]
fn scopes(top: usize) -> usize {
    let mut k = 0usize;
    let mut sum = 0u64;
    x8! { x8! {
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
        { let mut a = [0u64; 8]; a[black_box(k) % 8] = k as u64; sum += a[black_box(k + 1) % 8]; k += 1; }
    } }
    black_box(sum);
    top - sp()
}

fn main() {
    let depth = scopes(sp());
    println!("frame of scopes: {depth} bytes");
    assert!(depth < 8 * 1024, "640 disjoint 64-byte arrays took {depth} bytes of stack");
}
EOF
RUN forge build --release --no-llvm-fallback && target/release/t
