use pomodorum_domain::*;

use crate::commands::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    pub async fn list_webhooks(&self) -> Result<Vec<WebhookEndpoint>, AppError> {
        let Some(repo) = &self.webhooks else {
            return Ok(Vec::new());
        };
        Ok(repo.list_all().await?)
    }

    pub async fn save_webhook(&self, cmd: SaveWebhookCommand) -> Result<WebhookEndpoint, AppError> {
        let repo = self.webhooks.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de webhooks no configurado".to_string())
        })?;
        let name = cmd.name.trim().to_string();
        if name.is_empty() {
            return Err(DomainError::EmptyWebhookName.into());
        }
        let url = validate_webhook_url(&cmd.url)?;
        let now = self.clock.now_utc_ms();
        let existing = match cmd.id {
            Some(id) => repo.find_by_id(id).await?,
            None => None,
        };
        let id = cmd.id.unwrap_or_else(|| self.ids.next_webhook_id());
        let events = if cmd.events.is_empty() {
            vec![
                WebhookEventKind::SessionStarted,
                WebhookEventKind::SessionCompleted,
            ]
        } else {
            cmd.events
        };

        let endpoint = WebhookEndpoint {
            id,
            name,
            url,
            format: cmd.format,
            events,
            enabled: cmd.enabled,
            last_status_code: existing.as_ref().and_then(|e| e.last_status_code),
            last_error: existing.as_ref().and_then(|e| e.last_error.clone()),
            last_triggered_at_ms: existing.as_ref().and_then(|e| e.last_triggered_at_ms),
            created_at_ms: existing.as_ref().map(|e| e.created_at_ms).unwrap_or(now),
            updated_at_ms: now,
            deleted_at_ms: None,
        };
        repo.upsert(&endpoint).await?;

        if let (Some(secrets), Some(secret_val)) = (
            &self.secrets,
            cmd.secret.as_deref().filter(|s| !s.trim().is_empty()),
        ) {
            secrets.set_secret(&format!("webhook:{}", id.0), secret_val.trim())?;
        }

        Ok(endpoint)
    }

    pub async fn delete_webhook(&self, id: WebhookId) -> Result<(), AppError> {
        let Some(repo) = &self.webhooks else {
            return Ok(());
        };
        repo.soft_delete(id, self.clock.now_utc_ms()).await?;
        if let Some(secrets) = &self.secrets {
            let _ = secrets.delete_secret(&format!("webhook:{}", id.0));
        }
        Ok(())
    }

    pub async fn test_webhook(&self, id: WebhookId) -> Result<WebhookDeliveryResult, AppError> {
        let (Some(repo), Some(dispatcher)) = (&self.webhooks, &self.webhook_dispatcher) else {
            return Err(
                DomainError::Storage("subsistema de webhooks no configurado".to_string()).into(),
            );
        };
        let mut endpoint = repo.find_by_id(id).await?.ok_or(DomainError::NotFound {
            entity: "webhook",
            id: id.0.to_string(),
        })?;
        let secret = self
            .secrets
            .as_ref()
            .and_then(|s| s.get_secret(&format!("webhook:{}", id.0)).ok().flatten());
        let now = self.clock.now_utc_ms();
        let payload = WebhookPayload {
            event: WebhookEventKind::SessionStarted,
            occurred_at_ms: now,
            session_id: None,
            intention: "Pomodorum Test Webhook".to_string(),
            category_name: Some("Session".to_string()),
            task_title: None,
            planned_duration_ms: 25 * 60_000,
            actual_duration_ms: 0,
            focus_rating: None,
        };
        let res = dispatcher
            .dispatch(&endpoint, secret.as_deref(), &payload)
            .await?;
        endpoint.last_status_code = res.status_code;
        endpoint.last_error = res.error.clone();
        endpoint.last_triggered_at_ms = Some(now);
        endpoint.updated_at_ms = now;
        repo.upsert(&endpoint).await?;
        Ok(res)
    }

    pub(crate) async fn dispatch_webhooks(&self, payload: WebhookPayload) {
        let (Some(repo), Some(dispatcher)) = (&self.webhooks, &self.webhook_dispatcher) else {
            return;
        };
        let Ok(endpoints) = repo.list_all().await else {
            return;
        };
        let now = self.clock.now_utc_ms();
        for mut endpoint in endpoints {
            if !endpoint.enabled || !endpoint.events.contains(&payload.event) {
                continue;
            }
            let secret = self.secrets.as_ref().and_then(|s| {
                s.get_secret(&format!("webhook:{}", endpoint.id.0))
                    .ok()
                    .flatten()
            });
            if let Ok(res) = dispatcher
                .dispatch(&endpoint, secret.as_deref(), &payload)
                .await
            {
                endpoint.last_status_code = res.status_code;
                endpoint.last_error = res.error;
                endpoint.last_triggered_at_ms = Some(now);
                endpoint.updated_at_ms = now;
                let _ = repo.upsert(&endpoint).await;
            }
        }
    }
}
