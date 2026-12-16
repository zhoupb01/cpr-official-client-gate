# 固定 Rust 1.99.1，附带 clippy、rustfmt 和 x86_64 Linux 交叉链接器
FROM rust:1.99.1-bookworm
RUN rustup component add clippy rustfmt \
 && rustup target add x86_64-unknown-linux-gnu \
 && apt-get update && apt-get install -y --no-install-recommends gcc-x86-64-linux-gnu libc6-dev-amd64-cross \
 && rm -rf /var/lib/apt/lists/*
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
