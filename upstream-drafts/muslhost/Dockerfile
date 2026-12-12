# syntax=docker/dockerfile:1
FROM alpine:3.24@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf
RUN apk add --no-cache gcc musl-dev rustup \
 && rustup-init -y --profile minimal --default-toolchain nightly-2026-11-13 \
      --component rustc-dev,rust-src,llvm-tools
ENV PATH=/root/.forge/bin:/root/.cargo/bin:$PATH
ARG FORGE=0xtlt/forge/tar.gz/9e2ba9060ff6be09ac686a755f630f339b52504b
ADD https://codeload.github.com/${FORGE} /forge.tar.gz
RUN mkdir /forge && tar -xzf /forge.tar.gz -C /forge --strip-components=1 && cd /forge \
 && RUSTFLAGS="-C target-feature=-crt-static" \
    cargo build --release -p rustc_codegen_forge --target-dir target-plugin \
 && cargo build --release -p forge-tool \
 && target/release/forge setup --no-download --backend target-plugin/release/librustc_codegen_forge.so
WORKDIR /t
COPY <<'EOF' Cargo.toml
[package]
name = "t"
edition = "2024"
EOF
COPY <<'EOF' src/main.rs
fn main() {
    println!("{}", (1..=10u64).product::<u64>());
}
EOF
RUN forge doctor; forge build --release --no-llvm-fallback && target/release/t
