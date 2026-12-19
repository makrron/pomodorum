-- Cuentas de calendario externas, caché local de eventos y cola de exportación idempotente.

CREATE TABLE IF NOT EXISTS calendar_accounts (
    id TEXT PRIMARY KEY NOT NULL,
    provider TEXT NOT NULL,
    display_name TEXT NOT NULL,
    endpoint_url TEXT NOT NULL,
    calendar_href TEXT,
    username TEXT,
    color_hex TEXT NOT NULL,
    read_enabled INTEGER NOT NULL DEFAULT 1,
    write_target INTEGER NOT NULL DEFAULT 0,
    sync_cursor TEXT,
    last_synced_at_ms INTEGER,
    last_error TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    deleted_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS external_calendar_events (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL REFERENCES calendar_accounts(id),
    external_uid TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    location TEXT NOT NULL DEFAULT '',
    meeting_url TEXT,
    starts_at_ms INTEGER NOT NULL,
    ends_at_ms INTEGER NOT NULL,
    all_day INTEGER NOT NULL DEFAULT 0,
    color_hex TEXT NOT NULL,
    calendar_name TEXT NOT NULL,
    is_pomodorum_export INTEGER NOT NULL DEFAULT 0,
    updated_at_ms INTEGER NOT NULL,
    UNIQUE(account_id, external_uid, starts_at_ms)
);

CREATE INDEX IF NOT EXISTS idx_ext_events_range
    ON external_calendar_events(starts_at_ms, ends_at_ms);

CREATE INDEX IF NOT EXISTS idx_ext_events_account
    ON external_calendar_events(account_id);

CREATE TABLE IF NOT EXISTS session_calendar_exports (
    session_id TEXT NOT NULL REFERENCES sessions(id),
    account_id TEXT NOT NULL REFERENCES calendar_accounts(id),
    external_uid TEXT NOT NULL,
    external_etag TEXT,
    status TEXT NOT NULL,
    last_error TEXT,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY(session_id, account_id)
);
