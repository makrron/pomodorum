FROM node:22-slim AS frontend-builder

WORKDIR /app/apps/pomodorum-client
COPY apps/pomodorum-client/package.json apps/pomodorum-client/package-lock.json ./
RUN npm ci
COPY apps/pomodorum-client/ ./
COPY apps/pomodorum-extension/matcher.js /app/apps/pomodorum-extension/matcher.js
COPY apps/pomodorum-extension/matcher.d.ts /app/apps/pomodorum-extension/matcher.d.ts
RUN npm run build

FROM rust:1-slim-bookworm AS rust-builder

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

RUN cargo build --release -p pomodorum-web

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=rust-builder /app/target/release/pomodorum-web /usr/local/bin/pomodorum-web
COPY --from=frontend-builder /app/apps/pomodorum-client/dist /app/dist

VOLUME ["/data"]
EXPOSE 8788
ENV WEB_BIND_ADDR=0.0.0.0:8788
ENV WEB_DATA_DIR=/data/web
ENV WEB_DIST_DIR=/app/dist
ENV WEB_SYNC_SERVER_URL=http://pomodorum-sync-server:8787

CMD ["pomodorum-web"]
