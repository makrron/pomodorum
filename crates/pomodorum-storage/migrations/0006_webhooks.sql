CREATE TABLE IF NOT EXISTS webhooks (
    id                   TEXT PRIMARY KEY NOT NULL,
    name                 TEXT NOT NULL,
    url                  TEXT NOT NULL,
    format               TEXT NOT NULL DEFAULT 'generic_json'
        CHECK (format IN ('generic_json', 'slack', 'discord', 'home_assistant')),
    events_json          TEXT NOT NULL DEFAULT '["session_started","session_completed"]',
    enabled              INTEGER NOT NULL DEFAULT 1,
    last_status_code     INTEGER NULL,
    last_error           TEXT NULL,
    last_triggered_at_ms INTEGER NULL,
    created_at_ms        INTEGER NOT NULL,
    updated_at_ms        INTEGER NOT NULL,
    deleted_at_ms        INTEGER NULL
);

CREATE INDEX IF NOT EXISTS idx_webhooks_active
    ON webhooks (created_at_ms ASC)
    WHERE deleted_at_ms IS NULL;
