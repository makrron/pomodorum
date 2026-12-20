<div align="center">

# Pomodorum

**A calm, local-first deep work and Pomodoro suite built with Rust, Tauri v2, React, and SQLite.**

End-to-end encrypted multi-device sync · Self-hosted web app · Browser distraction blocker · AI assistant MCP server

[![Latest Release](https://img.shields.io/github/v/release/makrron/pomodorum?style=flat-square&color=E05A47)](https://github.com/makrron/pomodorum/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/makrron/pomodorum/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/makrron/pomodorum/actions/workflows/ci.yml)
[![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg?style=flat-square)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Rust-Tauri_v2-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Docker Multi-Arch](https://img.shields.io/badge/Docker-amd64%20%7C%20arm64-2496ED?style=flat-square&logo=docker)](https://github.com/makrron/pomodorum/pkgs/container/pomodorum-web)

[Screenshots](#screenshots) · [Downloads](#downloads) · [Features](#features) · [Self-Hosting](#self-hosting-with-docker-compose) · [AI & MCP](#ai-assistants-mcp) · [Wiki](https://github.com/makrron/pomodorum/wiki) · [Build from Source](#building-from-source)

</div>

---

Inspired by [Session](https://stayinsession.com/), **Pomodorum** is designed for uninterrupted focus without cloud lock-in, subscriptions, or telemetry. Your data stays on your devices in SQLite WAL, syncs privately with optional zero-knowledge encryption, and works completely offline.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/focus-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/focus-light.png" />
    <img src="assets/screenshots/focus-dark.png" alt="Pomodorum focus timer and 24-hour timeline" width="100%" />
  </picture>
</p>

## Screenshots

| Focus Dial & Timeline (Light Mode) | Daily Agenda & Time Budget |
| :---: | :---: |
| ![Focus dial and 24h timeline in light mode](assets/screenshots/focus-light.png) | ![Daily Agenda with capture inbox, Top 3 priorities, and Time Budget](assets/screenshots/agenda.png) |

| Tasks & Time Estimates | Analytics & Session Reflections |
| :---: | :---: |
| ![Tasks view with progress bars, estimates, and recurrence](assets/screenshots/tasks.png) | ![Monthly analytics chart, focus ratings, and session log](assets/screenshots/analytics.png) |

## Features

| Area | What you get |
| :--- | :--- |
| **Mindful Focus Timer** | Interactive 60-tick dial (focus & break modes), pre-session breathing guide, focus overflow tracking, floating Mini-Timer, system tray countdown, global shortcuts, and native audio cues. |
| **Tasks, Agenda & Rituals** | To-Do list with estimates and recurrence (`daily`, `weekdays`, `weekly`), daily agenda with carry-over, real **Time Budget** calculation, startup/shutdown rituals, and a `Ctrl/Cmd + K` command palette. |
| **24h Timeline & Calendars** | Drag, resize, split, merge, and time-block directly on the daily timeline. Connects with **CalDAV** (RFC 4791 auto-discovery), **ICS/Webcal** feeds, and native OS calendars. |
| **Analytics & Reflections** | Post-session focus rating, mood, and notes; daily/weekly/monthly breakdowns by category and task (estimated vs. actual); CSV, JSON, and Markdown exports. |
| **PPF v1 Planning Format** | Import/export structured plans (`pomodorum.plan/v1`) with dry-run preview, conflict resolution (`skip` / `update` / `duplicate`), reusable templates, and batch undo. |
| **Distraction Blocking** | Native desktop app watcher plus a companion **WebExtension MV3** for Chrome, Brave, Edge, and Firefox with path-level rules, allowlists, and strict fail-open behavior. |
| **Local-First & E2EE Sync** | 100% offline SQLite WAL with three delta sync transports and optional **Argon2id + XChaCha20-Poly1305** E2EE: append-only folder, self-hosted sync server (with live SSE), or direct P2P (mDNS-SD / Tailscale). |
| **Self-Hosted Web App** | Full UI served by **`pomodorum-web`** (`:8788`) backed by Rust + SQLite, syncing as a first-class device against **`pomodorum-sync-server`**. |
| **AI Assistants (MCP)** | Model Context Protocol server supporting local `--stdio` and authenticated remote `--http` (Streamable HTTP / SSE) modes with human-in-the-loop guardrails. |

---

## Downloads

Pre-built binaries and installers are published on the [Releases](https://github.com/makrron/pomodorum/releases) page:

| Platform | Artifacts | Auto-Updates |
| :--- | :--- | :---: |
| **Linux** | `.AppImage`, `.deb`, `.rpm` | `.AppImage` |
| **Windows** | NSIS installer (`-setup.exe`) | Yes |
| **macOS** | Universal `.dmg` (Apple Silicon & Intel), `.app.tar.gz` | Yes |
| **Browser Extension** | `pomodorum-extension-v*.zip` / `.xpi` (Manifest V3) | Manual |
| **Server / CLI** | `pomodorum-sync-server`, `pomodorum-mcp` | — |

### Multi-Architecture Docker Images (`linux/amd64`, `linux/arm64`)

- `ghcr.io/makrron/pomodorum-sync-server`
- `ghcr.io/makrron/pomodorum-web`
- `ghcr.io/makrron/pomodorum-mcp`

---

## Architecture

```mermaid
flowchart LR
    Desktop["Desktop App\n(Tauri v2 + SQLite WAL)"] <-->|Delta Sync / E2EE + SSE| Sync["pomodorum-sync-server\n(:8787)"]
    Ext["WebExtension MV3\n(Chrome / Firefox)"] <-->|Local Bridge :47821| Desktop
    Web["pomodorum-web\n(:8788 + SQLite WAL)"] <-->|Internal Sync + SSE| Sync
    AI["AI Assistants\n(Claude / Cursor)"] <-->|MCP stdio / HTTP :8789| MCP["pomodorum-mcp"]
    MCP <-->|Live Bridge / SQLite WAL| Web
    MCP -.->|Local Bridge| Desktop
```

---

## Self-Hosting with Docker Compose

The [`umbrel-app/`](umbrel-app/) directory contains a unified stack ready for Docker Compose or Umbrel:

- **`pomodorum-sync-server`** (`:8787`) — zero-knowledge E2EE delta sync hub, live session SSE stream, and embedded dashboard (`GET /`).
- **`pomodorum-web`** (`:8788`) — self-hosted web client backed by `AppService` + SQLite WAL.
- **`pomodorum-mcp`** (`:8789`, optional profile `mcp`) — remote MCP Streamable HTTP / SSE server protected by a Bearer token.

```bash
cd umbrel-app
cp .env.example .env
# Set SYNC_PAIRING_SECRET, optional WEB_E2EE_PASSPHRASE, and MCP_AUTH_TOKEN (if using MCP)

# Start sync-server + web app
docker compose up -d

# Or include the optional remote MCP server
docker compose --profile mcp up -d
```

- **Pomodorum Web**: `http://<your-server>:8788`
- **Sync Server Dashboard**: `http://<your-server>:8787`

| Variable | Service | Purpose |
| :--- | :--- | :--- |
| `SYNC_PAIRING_SECRET` | `sync-server`, `web` | Shared secret required to pair devices and access dashboard APIs |
| `SYNC_MAINTENANCE_INTERVAL_SECS` | `sync-server` | Periodic compaction & WAL checkpoint interval (default: `21600`s) |
| `SYNC_COMPACT_KEEP_TAIL` | `sync-server` | Minimum recent envelopes retained after compaction (default: `50`) |
| `WEB_E2EE_PASSPHRASE` | `web` | Optional E2EE passphrase for encrypted sync (also configurable in UI) |
| `MCP_AUTH_TOKEN` | `web`, `mcp` | Bearer token protecting `/mcp` and the internal live bridge |

> **Warning:** Never sync `pomodorum.db`, `-wal`, or `-shm` SQLite files directly via cloud drives or Syncthing across devices. Always use one of Pomodorum's delta sync transports.

---

## AI Assistants (MCP)

### Local (`stdio`)

Add to your MCP client configuration (Claude Desktop, Cursor, etc.):

```json
{
  "mcpServers": {
    "pomodorum": {
      "command": "/path/to/pomodorum-mcp",
      "args": []
    }
  }
}
```

When the desktop app is open, `pomodorum-mcp` talks to it through an authenticated local bridge so mutations reflect immediately in the UI. When closed, it falls back safely to SQLite WAL.

### Remote (`Streamable HTTP / SSE`)

```bash
pomodorum-mcp --http 0.0.0.0:8789 --auth-token "$MCP_AUTH_TOKEN" --data-dir /data/web
```

Authenticated endpoints (`Authorization: Bearer <MCP_AUTH_TOKEN>`):
- `POST / GET / DELETE /mcp` — Streamable HTTP transport
- `GET /sse` & `POST /messages?sessionId=<id>` — Legacy SSE transport
- `GET /health` — Unauthenticated health check

---

## Documentation

Explore the [GitHub Wiki](https://github.com/makrron/pomodorum/wiki) for step-by-step guides:

- [Home](https://github.com/makrron/pomodorum/wiki)
- [Self-Hosting (Docker & Umbrel)](https://github.com/makrron/pomodorum/wiki/Self-Hosting-Docker-and-Umbrel)
- [Sync & End-to-End Encryption](https://github.com/makrron/pomodorum/wiki/Sync-and-E2EE)
- [AI Assistants (MCP)](https://github.com/makrron/pomodorum/wiki/MCP-AI-Assistants)
- [Browser Extension](https://github.com/makrron/pomodorum/wiki/Browser-Extension)
- [Calendars (CalDAV & ICS)](https://github.com/makrron/pomodorum/wiki/Calendars-CalDAV-ICS)

---

## Building from Source

### Prerequisites

- **Rust** (stable toolchain via `rustup`)
- **Node.js 22+** and `npm`
- **Linux only**: `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`

```bash
# Rust workspace checks & tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Frontend typecheck, tests & production build
cd apps/pomodorum-client
npm ci
npx tsc -b --noEmit
npm test -- --run
npm run build

# Run desktop app in development mode
npm run tauri dev
```

### Repository Structure

```text
├── apps/
│   ├── pomodorum-client/        # React 19 + TypeScript + Tailwind v4 UI & Tauri v2 shell
│   └── pomodorum-extension/     # WebExtension MV3 (Chrome / Brave / Edge / Firefox)
├── assets/
│   └── screenshots/             # UI showcase screenshots (dark/light, agenda, tasks, analytics)
├── crates/
│   ├── pomodorum-domain/        # Pure FSM, entities & ports (zero I/O)
│   ├── pomodorum-app/           # Application services & background loops
│   ├── pomodorum-storage/       # SQLite WAL repositories, analytics & transactional outbox
│   ├── pomodorum-platform/      # OS adapters (blocker, DND, audio, idle, webhooks)
│   ├── pomodorum-calendar/      # CalDAV (RFC 4791), ICS/Webcal & native calendars
│   ├── pomodorum-sync-protocol/ # Delta envelopes, E2EE (Argon2id + XChaCha20-Poly1305)
│   ├── pomodorum-sync-client/   # Multi-transport sync coordinator & live SSE sync
│   ├── pomodorum-sync-server/   # Axum + SQLite sync hub & dashboard
│   ├── pomodorum-web/           # Self-hosted Axum web server (SPA + SSE + RPC)
│   └── pomodorum-mcp/           # MCP server (local stdio & remote HTTP/SSE)
├── docker/                      # Multi-arch Dockerfiles (sync-server, web, mcp)
└── umbrel-app/                  # Unified Docker Compose & Umbrel App Store manifest
```

---

## Security & Privacy

- Zero third-party telemetry, ads, or analytics.
- Rotating `VACUUM INTO` backups with `PRAGMA integrity_check` restore validation.
- Optional **Argon2id + HKDF-SHA256 + XChaCha20-Poly1305** E2EE ensures the sync server never sees plaintext data.

---

## License

Pomodorum is free and open-source software licensed under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`). See [LICENSE](LICENSE) for details.
