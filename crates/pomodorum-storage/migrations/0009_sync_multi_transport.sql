-- Infraestructura SQLite para sincronización multi-transporte (Carpeta Append-Only, HTTP Self-Hosted, P2P)

CREATE TABLE IF NOT EXISTS sync_config (
    id                INTEGER PRIMARY KEY CHECK (id = 1),
    device_id         TEXT NOT NULL,
    device_name       TEXT NOT NULL,
    mode              TEXT NOT NULL DEFAULT 'disabled'
        CHECK (mode IN ('disabled', 'folder', 'http_server', 'p2p')),
    folder_path       TEXT NULL,
    server_url        TEXT NULL,
    e2ee_enabled      INTEGER NOT NULL DEFAULT 0,
    auto_sync_enabled INTEGER NOT NULL DEFAULT 1,
    sync_interval_secs INTEGER NOT NULL DEFAULT 60,
    p2p_port          INTEGER NOT NULL DEFAULT 47219,
    last_sync_at_ms   INTEGER NULL,
    last_error        TEXT NULL,
    updated_at_ms     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_peer_cursors (
    transport_key  TEXT NOT NULL,
    peer_device_id TEXT NOT NULL,
    cursor_value   TEXT NOT NULL,
    updated_at_ms  INTEGER NOT NULL,
    PRIMARY KEY (transport_key, peer_device_id)
);

CREATE TABLE IF NOT EXISTS sync_applied_ops (
    op_id            TEXT PRIMARY KEY NOT NULL,
    source_device_id TEXT NOT NULL,
    entity_type      TEXT NOT NULL,
    entity_id        TEXT NOT NULL,
    applied_at_ms    INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sync_applied_ops_entity
    ON sync_applied_ops (entity_type, entity_id);

CREATE TABLE IF NOT EXISTS sync_paired_peers (
    peer_id       TEXT PRIMARY KEY NOT NULL,
    name          TEXT NOT NULL,
    address       TEXT NOT NULL,
    last_seen_ms  INTEGER NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
