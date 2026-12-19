-- Subcalendarios descubiertos por cuenta CalDAV con estado habilitado/deshabilitado por subcalendario.
ALTER TABLE calendar_accounts
    ADD COLUMN subcalendars_json TEXT NOT NULL DEFAULT '[]';
