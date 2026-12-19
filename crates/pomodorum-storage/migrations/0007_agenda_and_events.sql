ALTER TABLE tasks ADD COLUMN pinned_for_date TEXT NULL;

CREATE INDEX IF NOT EXISTS idx_tasks_pinned_date
    ON tasks (pinned_for_date, sort_order)
    WHERE deleted_at_ms IS NULL AND pinned_for_date IS NOT NULL;

CREATE TABLE IF NOT EXISTS agenda_events (
    id                      TEXT PRIMARY KEY NOT NULL,
    title                   TEXT NOT NULL,
    description             TEXT NOT NULL DEFAULT '',
    location                TEXT NOT NULL DEFAULT '',
    meeting_url             TEXT NULL,
    category_id             TEXT NULL REFERENCES categories(id) ON DELETE SET NULL,
    linked_task_id          TEXT NULL REFERENCES tasks(id) ON DELETE SET NULL,
    starts_at_ms            INTEGER NOT NULL,
    ends_at_ms              INTEGER NOT NULL,
    all_day                 INTEGER NOT NULL DEFAULT 0,
    color_hex               TEXT NOT NULL,
    reminder_offsets_json   TEXT NULL,
    created_at_ms           INTEGER NOT NULL,
    updated_at_ms           INTEGER NOT NULL,
    deleted_at_ms           INTEGER NULL
);

CREATE INDEX IF NOT EXISTS idx_agenda_events_range
    ON agenda_events (starts_at_ms, ends_at_ms)
    WHERE deleted_at_ms IS NULL;

CREATE TABLE IF NOT EXISTS agenda_items (
    id                TEXT PRIMARY KEY NOT NULL,
    agenda_date       TEXT NOT NULL,
    raw_text          TEXT NOT NULL,
    notes             TEXT NOT NULL DEFAULT '',
    kind              TEXT NOT NULL DEFAULT 'task_draft'
        CHECK (kind IN ('task_draft', 'event_draft', 'note')),
    triage_status     TEXT NOT NULL DEFAULT 'pending'
        CHECK (triage_status IN ('pending', 'promoted_to_task', 'promoted_to_event', 'snoozed', 'dismissed')),
    promoted_task_id  TEXT NULL REFERENCES tasks(id) ON DELETE SET NULL,
    promoted_event_id TEXT NULL REFERENCES agenda_events(id) ON DELETE SET NULL,
    captured_at_ms    INTEGER NOT NULL,
    updated_at_ms     INTEGER NOT NULL,
    deleted_at_ms     INTEGER NULL
);

CREATE INDEX IF NOT EXISTS idx_agenda_items_date_status
    ON agenda_items (agenda_date, triage_status, captured_at_ms)
    WHERE deleted_at_ms IS NULL;

CREATE TABLE IF NOT EXISTS event_reminder_deliveries (
    event_source     TEXT NOT NULL CHECK (event_source IN ('agenda', 'external')),
    event_key        TEXT NOT NULL,
    offset_mins      INTEGER NOT NULL,
    scheduled_for_ms INTEGER NOT NULL,
    delivered_at_ms  INTEGER NOT NULL,
    snoozed_until_ms INTEGER NULL,
    dismissed_at_ms  INTEGER NULL,
    PRIMARY KEY (event_source, event_key, offset_mins, scheduled_for_ms)
);
