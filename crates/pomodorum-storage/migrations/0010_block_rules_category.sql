ALTER TABLE block_rules
    ADD COLUMN category_id TEXT REFERENCES categories(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_block_rules_category
    ON block_rules (category_id)
    WHERE deleted_at_ms IS NULL;
