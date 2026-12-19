ALTER TABLE tasks ADD COLUMN recurrence_rule_json TEXT NULL;
ALTER TABLE tasks ADD COLUMN source_plan_id TEXT NULL;
ALTER TABLE tasks ADD COLUMN external_key TEXT NULL;

CREATE INDEX IF NOT EXISTS idx_tasks_source_plan
    ON tasks (source_plan_id)
    WHERE deleted_at_ms IS NULL AND source_plan_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_tasks_external_key
    ON tasks (external_key, updated_at_ms DESC)
    WHERE deleted_at_ms IS NULL AND external_key IS NOT NULL;

ALTER TABLE agenda_items ADD COLUMN source_plan_id TEXT NULL;
ALTER TABLE agenda_items ADD COLUMN external_key TEXT NULL;

CREATE INDEX IF NOT EXISTS idx_agenda_items_source_plan
    ON agenda_items (source_plan_id)
    WHERE deleted_at_ms IS NULL AND source_plan_id IS NOT NULL;

ALTER TABLE agenda_events ADD COLUMN source_plan_id TEXT NULL;
ALTER TABLE agenda_events ADD COLUMN external_key TEXT NULL;

CREATE INDEX IF NOT EXISTS idx_agenda_events_source_plan
    ON agenda_events (source_plan_id)
    WHERE deleted_at_ms IS NULL AND source_plan_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_agenda_events_external_key
    ON agenda_events (external_key, updated_at_ms DESC)
    WHERE deleted_at_ms IS NULL AND external_key IS NOT NULL;

CREATE TABLE IF NOT EXISTS plan_imports (
    id              TEXT PRIMARY KEY NOT NULL,
    plan_key        TEXT NULL,
    title           TEXT NOT NULL,
    anchor_date     TEXT NULL,
    summary_json    TEXT NOT NULL,
    imported_at_ms  INTEGER NOT NULL,
    undone_at_ms    INTEGER NULL
);

CREATE INDEX IF NOT EXISTS idx_plan_imports_recent
    ON plan_imports (imported_at_ms DESC);

CREATE TABLE IF NOT EXISTS plan_templates (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    ppf_json        TEXT NOT NULL,
    created_at_ms   INTEGER NOT NULL,
    updated_at_ms   INTEGER NOT NULL,
    deleted_at_ms   INTEGER NULL
);

CREATE INDEX IF NOT EXISTS idx_plan_templates_active
    ON plan_templates (updated_at_ms DESC)
    WHERE deleted_at_ms IS NULL;
