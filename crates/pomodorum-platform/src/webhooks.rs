//! Formateador y despachador HTTP saliente de webhooks (Generic JSON, Slack, Discord, Home Assistant).

use std::time::Duration;

use pomodorum_domain::{
    BoxFuture, DomainError, WebhookDeliveryResult, WebhookDispatcher, WebhookEndpoint,
    WebhookEventKind, WebhookFormat, WebhookPayload,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde_json::json;

fn event_slug(event: WebhookEventKind) -> &'static str {
    match event {
        WebhookEventKind::SessionStarted => "session_started",
        WebhookEventKind::SessionCompleted => "session_completed",
        WebhookEventKind::SessionAbandoned => "session_abandoned",
        WebhookEventKind::BreakStarted => "break_started",
        WebhookEventKind::BreakCompleted => "break_completed",
    }
}

fn event_human_summary(payload: &WebhookPayload) -> String {
    let mins = (payload.actual_duration_ms.max(payload.planned_duration_ms)) / 60_000;
    let label = if payload.intention.trim().is_empty() {
        "Pomodorum"
    } else {
        payload.intention.trim()
    };
    match payload.event {
        WebhookEventKind::SessionStarted => format!("🎯 Inicio de enfoque: {label} ({mins} min)"),
        WebhookEventKind::SessionCompleted => format!("✅ Sesión completada: {label} ({mins} min)"),
        WebhookEventKind::SessionAbandoned => format!("⏹ Sesión abandonada: {label}"),
        WebhookEventKind::BreakStarted => format!("☕ Descanso iniciado ({mins} min)"),
        WebhookEventKind::BreakCompleted => "⚡ Descanso finalizado".to_string(),
    }
}

/// Formatea el cuerpo JSON según el proveedor configurado en el webhook.
pub fn format_webhook_body(format: WebhookFormat, payload: &WebhookPayload) -> serde_json::Value {
    match format {
        WebhookFormat::GenericJson => serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        WebhookFormat::Slack => {
            let mut text = event_human_summary(payload);
            if let Some(cat) = &payload.category_name {
                text.push_str(&format!(" · [{cat}]"));
            }
            if let Some(task) = &payload.task_title {
                text.push_str(&format!(" · Tarea: {task}"));
            }
            json!({ "text": text })
        }
        WebhookFormat::Discord => {
            let summary = event_human_summary(payload);
            json!({
                "content": summary,
                "embeds": [{
                    "title": if payload.intention.trim().is_empty() { "Pomodorum" } else { payload.intention.trim() },
                    "color": if matches!(payload.event, WebhookEventKind::SessionStarted | WebhookEventKind::SessionCompleted) { 14633032 } else { 5658198 },
                    "fields": [
                        { "name": "Evento", "value": event_slug(payload.event), "inline": true },
                        { "name": "Categoría", "value": payload.category_name.as_deref().unwrap_or("Session"), "inline": true },
                        { "name": "Tarea", "value": payload.task_title.as_deref().unwrap_or("—"), "inline": true }
                    ]
                }]
            })
        }
        WebhookFormat::HomeAssistant => json!({
            "event": event_slug(payload.event),
            "focusing": matches!(payload.event, WebhookEventKind::SessionStarted),
            "on_break": matches!(payload.event, WebhookEventKind::BreakStarted),
            "intention": payload.intention,
            "category": payload.category_name,
            "task": payload.task_title,
            "duration_mins": (payload.actual_duration_ms.max(payload.planned_duration_ms)) / 60_000,
            "occurred_at_ms": payload.occurred_at_ms,
        }),
    }
}

fn is_local_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("://localhost")
        || lower.contains("://127.0.0.1")
        || lower.contains("://[::1]")
        || lower.contains(".local")
        || lower.contains("://192.168.")
        || lower.contains("://10.")
}

/// Despachador HTTP basado en `reqwest` con bypass de proxy para LAN/Umbrel/Home Assistant.
#[derive(Clone, Debug)]
pub struct HttpWebhookDispatcher {
    client: reqwest::Client,
    local_client: reqwest::Client,
}

impl Default for HttpWebhookDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpWebhookDispatcher {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let local_client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            local_client,
        }
    }
}

impl WebhookDispatcher for HttpWebhookDispatcher {
    fn dispatch<'a>(
        &'a self,
        endpoint: &'a WebhookEndpoint,
        secret: Option<&'a str>,
        payload: &'a WebhookPayload,
    ) -> BoxFuture<'a, Result<WebhookDeliveryResult, DomainError>> {
        Box::pin(async move {
            let body = format_webhook_body(endpoint.format, payload);
            let serialized =
                serde_json::to_string(&body).map_err(|e| DomainError::Platform(e.to_string()))?;
            let client = if is_local_url(&endpoint.url) {
                &self.local_client
            } else {
                &self.client
            };

            let mut req = client
                .post(&endpoint.url)
                .header(CONTENT_TYPE, "application/json")
                .header("X-Pomodorum-Event", event_slug(payload.event))
                .body(serialized);

            if let Some(token) = secret.map(str::trim).filter(|t| !t.is_empty()) {
                req = req.header(AUTHORIZATION, format!("Bearer {token}"));
            }

            match req.send().await {
                Ok(resp) => {
                    let code = resp.status().as_u16();
                    let ok = resp.status().is_success();
                    Ok(WebhookDeliveryResult {
                        status_code: Some(code),
                        ok,
                        error: if ok {
                            None
                        } else {
                            Some(format!("HTTP {code}"))
                        },
                    })
                }
                Err(err) => Ok(WebhookDeliveryResult {
                    status_code: None,
                    ok: false,
                    error: Some(err.to_string()),
                }),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_webhook_bodies_for_all_providers() {
        let payload = WebhookPayload {
            event: WebhookEventKind::SessionStarted,
            occurred_at_ms: 1_000,
            session_id: None,
            intention: "Deep Rust".into(),
            category_name: Some("Engineering".into()),
            task_title: Some("Phase 5".into()),
            planned_duration_ms: 25 * 60_000,
            actual_duration_ms: 0,
            focus_rating: None,
        };

        let slack = format_webhook_body(WebhookFormat::Slack, &payload);
        assert!(slack["text"].as_str().unwrap().contains("Deep Rust"));

        let discord = format_webhook_body(WebhookFormat::Discord, &payload);
        assert!(discord["embeds"][0]["title"]
            .as_str()
            .unwrap()
            .contains("Deep Rust"));

        let ha = format_webhook_body(WebhookFormat::HomeAssistant, &payload);
        assert_eq!(ha["focusing"], true);
        assert_eq!(ha["duration_mins"], 25);

        let generic = format_webhook_body(WebhookFormat::GenericJson, &payload);
        assert_eq!(generic["event"], "session_started");
    }
}
