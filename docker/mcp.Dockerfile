FROM rust:1-slim-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates/pomodorum-domain/Cargo.toml crates/pomodorum-domain/Cargo.toml
COPY crates/pomodorum-app/Cargo.toml crates/pomodorum-app/Cargo.toml
COPY crates/pomodorum-storage/Cargo.toml crates/pomodorum-storage/Cargo.toml
COPY crates/pomodorum-platform/Cargo.toml crates/pomodorum-platform/Cargo.toml
COPY crates/pomodorum-calendar/Cargo.toml crates/pomodorum-calendar/Cargo.toml
COPY crates/pomodorum-sync-protocol/Cargo.toml crates/pomodorum-sync-protocol/Cargo.toml
COPY crates/pomodorum-sync-server/Cargo.toml crates/pomodorum-sync-server/Cargo.toml
COPY crates/pomodorum-sync-client/Cargo.toml crates/pomodorum-sync-client/Cargo.toml
COPY crates/pomodorum-mcp/Cargo.toml crates/pomodorum-mcp/Cargo.toml
COPY crates/pomodorum-web/Cargo.toml crates/pomodorum-web/Cargo.toml
COPY crates/ crates/

RUN cargo build --release -p pomodorum-mcp

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/pomodorum-mcp /usr/local/bin/pomodorum-mcp

VOLUME ["/data"]
EXPOSE 8789
ENV POMODORUM_DATA_DIR=/data/web
ENV MCP_HTTP_BIND=0.0.0.0:8789
ENV MCP_LIVE_BRIDGE_URL=http://pomodorum-web:8788/api/v1/internal/mcp/call

CMD ["pomodorum-mcp"]
