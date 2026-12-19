CREATE TABLE IF NOT EXISTS tasks (
    id              TEXT PRIMARY KEY NOT NULL,
    title           TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    category_id     TEXT NULL REFERENCES categories(id) ON DELETE SET NULL,
    status          TEXT NOT NULL DEFAULT 'todo' CHECK (status IN ('todo', 'in_progress', 'done', 'archived')),
    priority        TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('low', 'medium', 'high')),
    estimated_mins  INTEGER NULL CHECK (estimated_mins IS NULL OR estimated_mins > 0),
    due_at_ms       INTEGER NULL,
    sort_order      INTEGER NOT NULL DEFAULT 0,
    completed_at_ms INTEGER NULL,
    created_at_ms   INTEGER NOT NULL,
    updated_at_ms   INTEGER NOT NULL,
    deleted_at_ms   INTEGER NULL
);

CREATE INDEX IF NOT EXISTS idx_tasks_status_order
    ON tasks (status, sort_order, created_at_ms DESC)
    WHERE deleted_at_ms IS NULL;

CREATE INDEX IF NOT EXISTS idx_tasks_category
    ON tasks (category_id)
    WHERE deleted_at_ms IS NULL;

ALTER TABLE sessions ADD COLUMN task_id TEXT NULL REFERENCES tasks(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_sessions_task_id
    ON sessions (task_id, started_at_ms)
    WHERE deleted_at_ms IS NULL;
