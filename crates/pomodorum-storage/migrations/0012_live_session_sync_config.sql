-- Preferencias por dispositivo para Live Session Sync (Fase 6E).
ALTER TABLE sync_config ADD COLUMN live_session_sync_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sync_config ADD COLUMN live_sync_apply_blocker INTEGER NOT NULL DEFAULT 1;
ALTER TABLE sync_config ADD COLUMN live_sync_mute_remote_audio INTEGER NOT NULL DEFAULT 1;
