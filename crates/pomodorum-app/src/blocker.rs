use std::sync::Arc;

use pomodorum_domain::*;

use crate::types::*;
use crate::AppService;

impl AppService {
    pub async fn list_block_rules(&self) -> Result<Vec<BlockRule>, AppError> {
        Ok(self.block_rules.list_active().await?)
    }

    pub async fn upsert_block_rule(
        &self,
        id: Option<BlockRuleId>,
        rule_type: BlockRuleType,
        pattern: String,
        enabled: bool,
        category_id: Option<CategoryId>,
    ) -> Result<BlockRule, AppError> {
        let trimmed = pattern.trim().to_string();
        if trimmed.is_empty() {
            return Err(DomainError::EmptyBlockRulePattern.into());
        }
        let now = self.clock.now_utc_ms();
        let existing_created = if let Some(rule_id) = id {
            self.block_rules
                .list_active()
                .await?
                .into_iter()
                .find(|r| r.id == rule_id)
                .map(|r| r.created_at_ms)
        } else {
            None
        };
        let rule = BlockRule {
            id: id.unwrap_or_else(|| self.ids.next_block_rule_id()),
            rule_type,
            pattern: trimmed,
            enabled,
            category_id,
            created_at_ms: existing_created.unwrap_or(now),
            updated_at_ms: now,
            deleted_at_ms: None,
        };
        self.block_rules.upsert(&rule).await?;
        self.sync_platform_block_rules().await;
        self.refresh_active_blocker().await;
        Ok(rule)
    }

    pub async fn delete_block_rule(&self, id: BlockRuleId) -> Result<(), AppError> {
        self.block_rules
            .soft_delete(id, self.clock.now_utc_ms())
            .await?;
        self.sync_platform_block_rules().await;
        self.refresh_active_blocker().await;
        Ok(())
    }

    pub fn list_block_packs(&self) -> Vec<BlockPack> {
        default_block_packs()
    }

    pub async fn apply_block_pack(
        &self,
        pack_id: &str,
        enabled: bool,
        category_id: Option<CategoryId>,
    ) -> Result<Vec<BlockRule>, AppError> {
        let pack = find_block_pack(pack_id)
            .ok_or_else(|| DomainError::UnknownBlockPack(pack_id.to_string()))?;
        let now = self.clock.now_utc_ms();
        let existing = self.block_rules.list_active().await?;

        if enabled {
            for domain in &pack.domains {
                let found = existing.iter().find(|r| {
                    r.rule_type == BlockRuleType::Website
                        && r.category_id == category_id
                        && (normalize_domain(&r.pattern).as_deref() == Some(domain.as_str())
                            || r.pattern.trim().eq_ignore_ascii_case(domain))
                });
                match found {
                    Some(prev) if prev.enabled => {}
                    Some(prev) => {
                        let mut updated = prev.clone();
                        updated.enabled = true;
                        updated.updated_at_ms = now;
                        self.block_rules.upsert(&updated).await?;
                    }
                    None => {
                        let rule = BlockRule {
                            id: self.ids.next_block_rule_id(),
                            rule_type: BlockRuleType::Website,
                            pattern: domain.clone(),
                            enabled: true,
                            category_id,
                            created_at_ms: now,
                            updated_at_ms: now,
                            deleted_at_ms: None,
                        };
                        self.block_rules.upsert(&rule).await?;
                    }
                }
            }
        } else {
            for rule in existing {
                if rule.rule_type != BlockRuleType::Website || rule.category_id != category_id {
                    continue;
                }
                let norm = normalize_domain(&rule.pattern)
                    .unwrap_or_else(|| rule.pattern.trim().to_ascii_lowercase());
                if pack.domains.iter().any(|d| d == &norm) {
                    self.block_rules.soft_delete(rule.id, now).await?;
                }
            }
        }

        self.sync_platform_block_rules().await;
        self.refresh_active_blocker().await;
        self.list_block_rules().await
    }

    pub async fn discover_installed_apps(&self) -> Result<Vec<DiscoveredApp>, AppError> {
        let platform = Arc::clone(&self.platform);
        let apps = tokio::task::spawn_blocking(move || platform.discover_installed_apps())
            .await
            .map_err(|e| DomainError::Platform(e.to_string()))??;
        Ok(apps)
    }

    pub async fn enforce_active_app_blocks(&self) -> Result<Vec<String>, AppError> {
        const APP_BLOCK_NOTIFY_COOLDOWN_MS: i64 = 5_000;

        let prefs = self.preferences.load().await?;
        if !prefs.blocker_enabled {
            return Ok(Vec::new());
        }
        let active_category_id = {
            let guard = self.runtime.lock().await;
            match &guard.timer {
                TimerState::Focusing { category_id, .. } => *category_id,
                _ => return Ok(Vec::new()),
            }
        };
        self.platform.set_blocker_context(active_category_id);
        let platform = Arc::clone(&self.platform);
        let closed_apps = tokio::task::spawn_blocking(move || platform.enforce_active_app_blocks())
            .await
            .map_err(|e| DomainError::Platform(e.to_string()))??;

        if !closed_apps.is_empty() {
            let now_ms = self.clock.now_utc_ms();
            let to_notify: Vec<String> = {
                let mut guard = self.app_block_notify_cooldowns.lock().await;
                guard.retain(|_, expires_at| *expires_at > now_ms);
                let mut fresh = Vec::new();
                for app in &closed_apps {
                    let key = app.trim().to_ascii_lowercase();
                    if !key.is_empty() && !guard.contains_key(&key) {
                        guard.insert(key, now_ms + APP_BLOCK_NOTIFY_COOLDOWN_MS);
                        fresh.push(app.clone());
                    }
                }
                fresh
            };

            if !to_notify.is_empty() {
                let is_en = prefs.language == UiLanguage::En;
                let (title, body) = format_blocked_app_notification(&to_notify, is_en);
                let notify_platform = Arc::clone(&self.platform);
                if let Err(err) =
                    tokio::task::spawn_blocking(move || notify_platform.notify(&title, &body))
                        .await
                        .map_err(|e| DomainError::Platform(e.to_string()))?
                {
                    tracing::warn!(?err, "error al notificar cierre de app bloqueada");
                }
                let _ = self.play_distraction_blocked_sound().await;
            }
        }

        Ok(closed_apps)
    }

    pub async fn play_distraction_blocked_sound(&self) -> Result<bool, AppError> {
        const BLOCK_SOUND_DEBOUNCE_MS: i64 = 1_500;

        let prefs = self.preferences.load().await?;
        if !prefs.sound_enabled {
            return Ok(false);
        }

        let now_ms = self.clock.now_utc_ms();
        {
            let mut last = self.last_block_sound_ms.lock().await;
            if *last > 0 && now_ms.saturating_sub(*last) < BLOCK_SOUND_DEBOUNCE_MS {
                return Ok(false);
            }
            *last = now_ms;
        }

        let platform = Arc::clone(&self.platform);
        if let Err(err) =
            tokio::task::spawn_blocking(move || platform.play_sound(SoundCue::DistractionBlocked))
                .await
                .map_err(|e| DomainError::Platform(e.to_string()))?
        {
            tracing::warn!(?err, "error al reproducir sonido de bloqueo");
            return Ok(false);
        }

        Ok(true)
    }

    pub async fn sync_platform_block_rules(&self) {
        if let Ok(rules) = self.block_rules.list_active().await {
            let _ = self.platform.sync_block_rules(&rules);
        }
    }

    pub(crate) async fn refresh_active_blocker(&self) {
        let Ok(prefs) = self.preferences.load().await else {
            return;
        };
        let (is_focusing, active_category_id) = {
            let guard = self.runtime.lock().await;
            match &guard.timer {
                TimerState::Focusing { category_id, .. } => (true, *category_id),
                _ => (false, None),
            }
        };
        self.platform.set_blocker_context(active_category_id);
        if is_focusing && prefs.blocker_enabled {
            let _ = self.platform.set_blocking(true);
            let _ = self.enforce_active_app_blocks().await;
        } else if !prefs.blocker_enabled {
            let _ = self.platform.set_blocking(false);
            self.app_block_notify_cooldowns.lock().await.clear();
            *self.last_block_sound_ms.lock().await = 0;
        }
    }

    pub fn blocker_status(&self) -> BlockerStatus {
        self.platform.blocker_status()
    }

    pub async fn extension_blocker_state(&self) -> Result<ExtensionBlockerState, AppError> {
        let now_ms = self.clock.now_utc_ms();
        let snapshot = self.snapshot().await;
        let prefs = self.preferences.load().await?;
        let active = snapshot.phase == TimerPhase::Focusing && prefs.blocker_enabled;

        let mut rules_out: Vec<WebsiteRuleSpec> = Vec::new();
        let mut category_name: Option<String> = None;

        if active {
            let rules = self.block_rules.list_active().await?;
            for rule in filter_rules_for_category(&rules, snapshot.category_id) {
                if rule.rule_type == BlockRuleType::Website {
                    for spec in expand_website_rule_specs(&rule.pattern) {
                        if !rules_out.contains(&spec) {
                            rules_out.push(spec);
                        }
                    }
                }
            }
            if let Some(cat_id) = snapshot.category_id {
                if let Ok(cats) = self.categories.list_active().await {
                    category_name = cats.into_iter().find(|c| c.id == cat_id).map(|c| c.name);
                }
            }
        }

        let phase = match snapshot.phase {
            TimerPhase::Idle => "idle",
            TimerPhase::Breathing => "breathing",
            TimerPhase::Focusing => "focusing",
            TimerPhase::Paused => "paused",
            TimerPhase::FocusOverflow => "focus_overflow",
            TimerPhase::Reflecting => "reflecting",
            TimerPhase::OnBreak => "on_break",
            TimerPhase::BreakOverflow => "break_overflow",
        }
        .to_string();

        Ok(ExtensionBlockerState {
            active,
            phase,
            intention: snapshot.intention,
            category_name,
            remaining_ms: snapshot.remaining_ms,
            formatted_remaining: snapshot.formatted_remaining,
            rules: rules_out,
            server_time_ms: now_ms,
            blocked_rules_count: 0,
            today: None,
            sync: None,
        })
    }

    pub async fn quick_block_website_from_extension(
        &self,
        pattern: String,
        use_active_category: bool,
    ) -> Result<BlockRule, AppError> {
        let trimmed = pattern.trim().to_string();
        if trimmed.is_empty() {
            return Err(DomainError::EmptyBlockRulePattern.into());
        }
        if parse_website_rule(&trimmed).is_none() {
            return Err(DomainError::InvalidBlockRulePattern(pattern).into());
        }
        let category_id = if use_active_category {
            self.snapshot().await.category_id
        } else {
            None
        };
        let existing = self.block_rules.list_active().await?;
        if let Some(found) = existing.into_iter().find(|r| {
            r.rule_type == BlockRuleType::Website
                && r.category_id == category_id
                && r.pattern.trim().eq_ignore_ascii_case(&trimmed)
        }) {
            if found.enabled {
                return Ok(found);
            }
            return self
                .upsert_block_rule(
                    Some(found.id),
                    BlockRuleType::Website,
                    found.pattern,
                    true,
                    category_id,
                )
                .await;
        }
        self.upsert_block_rule(None, BlockRuleType::Website, trimmed, true, category_id)
            .await
    }
}

fn format_blocked_app_notification(apps: &[String], is_en: bool) -> (String, String) {
    if apps.len() == 1 {
        let app = &apps[0];
        if is_en {
            (
                "App blocked during Focus".to_string(),
                format!("You have an active focus session and \"{app}\" is on your block list."),
            )
        } else {
            (
                "App bloqueada durante Focus".to_string(),
                format!(
                    "Tienes una sesión de enfoque activa y «{app}» está en tu lista de bloqueo."
                ),
            )
        }
    } else {
        let list = apps.join(", ");
        if is_en {
            (
                "Apps blocked during Focus".to_string(),
                format!(
                    "You have an active focus session and these apps are on your block list: {list}."
                ),
            )
        } else {
            (
                "Apps bloqueadas durante Focus".to_string(),
                format!(
                    "Tienes una sesión de enfoque activa y estas apps están en tu lista de bloqueo: {list}."
                ),
            )
        }
    }
}
