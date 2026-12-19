# Pomodorum

A calm, local-first deep work and Pomodoro suite built with **Rust**, **Tauri v2**, **React**, and **SQLite** — featuring end-to-end encrypted (E2EE) multi-device synchronization, a self-hosted web app, a browser distraction-blocking extension, and an MCP server for AI assistants.

Inspired by [Session](https://stayinsession.com/).

[![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg)](LICENSE)

---

## Features

- **Mindful Focus Timer**: Interactive 60-tick dial (focus & break modes), pre-session breathing guide, focus overflow tracking, floating Mini-Timer, system tray countdown, global shortcuts, and native audio cues.
- **Tasks, Daily Agenda & Rituals**: Built-in To-Do list with time estimates and recurrence (`daily`, `weekdays`, `weekly`), hot-capture daily agenda with carry-over, real **Time Budget** calculation, startup/shutdown rituals, and a `Ctrl/Cmd + K` command palette.
- **Editable 24h Timeline & Calendars**: Direct drag, resize, split, merge, and time-blocking on the daily timeline. Connects with **CalDAV** (RFC 4791 auto-discovery), **ICS/Webcal** feeds, and native OS calendars.
- **Analytics & Reflections**: Post-session focus rating, mood, and notes; daily/weekly/monthly breakdowns by category and task (estimated vs. actual); CSV, JSON, and Markdown exports.
- **PPF v1 Planning Format**: Import and export structured plans (`pomodorum.plan/v1`) with dry-run preview, conflict resolution (`skip` / `update` / `duplicate`), reusable templates, and batch undo.
- **Distraction Blocking**: Native process watcher for desktop apps plus a companion **WebExtension MV3** (`apps/pomodorum-extension`) for Chrome, Brave, Edge, and Firefox with path-level rules, allowlists, and strict fail-open behavior.
- **Local-First & E2EE Sync**: Works 100% offline on SQLite WAL. Synchronize across devices using any of three transports with optional **Argon2id + XChaCha20-Poly1305** E2EE:
  1. Append-only cloud/Syncthing folder (`.pds` delta files).
  2. Self-hosted **`pomodorum-sync-server`** (with live session SSE sync & observability dashboard).
  3. Direct **P2P** over LAN (mDNS-SD) or Tailscale.
- **Self-Hosted Web App (`pomodorum-web`)**: Run the full UI in any browser backed by Rust + SQLite, syncing with your desktop devices via `pomodorum-sync-server`.
- **AI Assistant Integration (`pomodorum-mcp`)**: Model Context Protocol server supporting both local `--stdio` and authenticated remote `--http` (Streamable HTTP / SSE) modes with human-in-the-loop guardrails.

---

## Downloads

Pre-built binaries and installers are published on the [Releases](https://github.com/makrron/pomodorum/releases) page:

| Platform | Artifacts |
| :--- | :--- |
| **Linux** | `.AppImage` (with auto-updater), `.deb`, `.rpm` |
| **Windows** | NSIS installer (`-setup.exe`, with auto-updater) |
| **macOS** | Universal `.dmg` (Apple Silicon & Intel) and `.app.tar.gz` |
| **Browser Extension** | `pomodorum-extension-v*.zip` / `.xpi` (Manifest V3) |
| **Self-Hosted / CLI** | `pomodorum-sync-server`, `pomodorum-mcp` |

Multi-architecture Docker images (`linux/amd64`, `linux/arm64`) are published to GitHub Container Registry:

- `ghcr.io/makrron/pomodorum-sync-server`
- `ghcr.io/makrron/pomodorum-web`
- `ghcr.io/makrron/pomodorum-mcp`

---

## Self-Hosting with Docker Compose (or Umbrel)

The [`umbrel-app/`](umbrel-app/) directory contains a ready-to-use unified stack that runs:

- **`pomodorum-sync-server`** (`:8787`) — zero-knowledge E2EE delta sync server, live session SSE stream, and embedded dashboard (`GET /`).
- **`pomodorum-web`** (`:8788`) — self-hosted web client backed by `AppService` + SQLite WAL, connected internally to `pomodorum-sync-server`.
- **`pomodorum-mcp`** (`:8789`, optional profile `mcp`) — remote MCP Streamable HTTP / SSE server secured by a Bearer token.

```bash
cd umbrel-app
cp .env.example .env
# Edit .env to set SYNC_PAIRING_SECRET, WEB_E2EE_PASSPHRASE (optional), and MCP_AUTH_TOKEN (if enabling MCP)

# Start sync-server + web app
docker compose up -d

# Or include the optional remote MCP server
docker compose --profile mcp up -d
```

Open `http://<your-server>:8788` for **Pomodorum Web** and `http://<your-server>:8787` for the **Sync Server Dashboard**.

### Key Environment Variables

| Variable | Service | Purpose |
| :--- | :--- | :--- |
| `SYNC_PAIRING_SECRET` | `sync-server`, `web` | Shared secret required to pair devices and access the dashboard API |
| `SYNC_MAINTENANCE_INTERVAL_SECS` | `sync-server` | Periodic compaction & WAL checkpoint interval (default: `21600`s / 6h) |
| `SYNC_COMPACT_KEEP_TAIL` | `sync-server` | Minimum recent envelopes retained after compaction (default: `50`) |
| `WEB_E2EE_PASSPHRASE` | `web` | Optional E2EE passphrase for syncing encrypted envelopes (also configurable in UI) |
| `MCP_AUTH_TOKEN` | `web`, `mcp` | Bearer token protecting both `/mcp` and the internal live bridge |

> **Important:** Never sync `pomodorum.db`, `-wal`, or `-shm` SQLite files directly via Syncthing or cloud drives across devices. Always use one of Pomodorum's delta sync transports.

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

When the desktop app is open, `pomodorum-mcp` connects through an authenticated local bridge so mutations reflect immediately in the UI; when closed, it falls back safely to SQLite WAL.

### Remote (`Streamable HTTP / SSE`)

```bash
pomodorum-mcp --http 0.0.0.0:8789 --auth-token "$MCP_AUTH_TOKEN" --data-dir /data/web
```

Endpoints (require `Authorization: Bearer <MCP_AUTH_TOKEN>`):
- `POST / GET / DELETE /mcp` — Streamable HTTP transport
- `GET /sse` & `POST /messages?sessionId=<id>` — Legacy SSE transport
- `GET /health` — Unauthenticated health check

---

## Building from Source

### Prerequisites

- Rust (stable toolchain via `rustup`)
- Node.js 22+ and `npm`
- On Linux: Tauri v2 system dependencies (`libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`)

### Commands

```bash
# Verify & test the Rust workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Frontend typecheck, tests & production build
cd apps/pomodorum-client
npm ci
npx tsc -b --noEmit
npm test -- --run
npm run build

# Run the desktop app in development mode
npm run tauri dev
```

### Repository Structure

```text
├── apps/
│   ├── pomodorum-client/       # React 19 + TypeScript + Tailwind v4 UI & Tauri v2 shell
│   └── pomodorum-extension/    # WebExtension MV3 (Chrome / Brave / Edge / Firefox)
├── crates/
│   ├── pomodorum-domain/       # Pure FSM, entities & ports (zero I/O)
│   ├── pomodorum-app/          # Application services & background loops
│   ├── pomodorum-storage/      # SQLite WAL repositories, analytics & transactional outbox
│   ├── pomodorum-platform/     # OS adapters (blocker, DND, audio, idle, webhooks)
│   ├── pomodorum-calendar/     # CalDAV (RFC 4791), ICS/Webcal & native calendars
│   ├── pomodorum-sync-protocol/# Delta envelopes, E2EE (Argon2id + XChaCha20-Poly1305)
│   ├── pomodorum-sync-client/  # Multi-transport sync coordinator & live SSE sync
│   ├── pomodorum-sync-server/  # Axum + SQLite sync hub & dashboard
│   ├── pomodorum-web/          # Self-hosted Axum web server (SPA + SSE + RPC)
│   └── pomodorum-mcp/          # MCP server (local stdio & remote HTTP/SSE)
├── docker/                     # Multi-arch Dockerfiles (sync-server, web, mcp)
└── umbrel-app/                 # Unified Docker Compose & Umbrel App Store manifest
```

---

## Security & Privacy

- Zero third-party telemetry or analytics.
- Local-first storage with rotating `VACUUM INTO` backups and `PRAGMA integrity_check` restore validation.
- Optional end-to-end encryption (`Argon2id` + `HKDF-SHA256` + `XChaCha20-Poly1305`) ensures the sync server never sees plaintext user data.

---

## License

Pomodorum is free and open-source software licensed under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`). See [LICENSE](LICENSE) for details.
