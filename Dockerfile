# Multi-stage build pinned to the same toolchain as rust-toolchain.toml
FROM rust:1.100.0-slim AS builder

WORKDIR /app

# OpenSSL headers for crates that link against system OpenSSL (e.g. native-tls)
RUN apt-get update && \
    apt-get install -y --no-install-recommends \
        pkg-config \
        libssl-dev \
        ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Copy manifests first for better layer caching
COPY Cargo.toml Cargo.lock ./
COPY src ./src

# Build release binary
RUN cargo build --release --locked

# Runtime stage
FROM debian:bookworm-slim

RUN apt-get update && \
    apt-get install -y --no-install-recommends \
        ca-certificates \
        libssl3 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/bot /app/bot

RUN mkdir -p /data

ENV DATABASE_PATH=/data/trades.db
ENV RUST_LOG=info
# Safety: container default is paper mode (never live unless env overrides)
ENV LIVE_TRADING_ENABLED=false

CMD ["/app/bot"]
