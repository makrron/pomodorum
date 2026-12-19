//! Bus de eventos en tiempo real vía Server-Sent Events (`GET /api/v1/events`).

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;

use pomodorum_app::TimerSnapshot;
use pomodorum_domain::{IdleDetectedEvent, Preferences, UpcomingEventReminder};

use crate::WebAppState;

/// Payload de conflicto de sesión en vivo enviado por SSE.
#[derive(Clone, Debug, Serialize)]
pub struct LiveSyncConflictPayload {
    pub remote_session_id: Option<String>,
    pub owner_device_name: String,
    pub phase: String,
    pub intention: String,
    pub remaining_ms: u64,
}

/// Eventos emitidos al frontend web sobre `EventSource`.
#[derive(Clone, Debug)]
pub enum WebEvent {
    TimerState(Box<TimerSnapshot>),
    PreferencesUpdated(Box<Preferences>),
    UpcomingReminder(Box<UpcomingEventReminder>),
    IdleDetected(Box<IdleDetectedEvent>),
    McpDataChanged,
    SyncDataChanged,
    LiveConflict(Box<LiveSyncConflictPayload>),
    ExtensionDataChanged,
}

impl WebEvent {
    fn to_sse_event(&self) -> Option<Event> {
        let (name, data) = match self {
            Self::TimerState(snap) => ("timer:state", serde_json::to_string(snap).ok()?),
            Self::PreferencesUpdated(prefs) => {
                ("preferences:updated", serde_json::to_string(prefs).ok()?)
            }
            Self::UpcomingReminder(rem) => {
                ("agenda:upcoming_reminder", serde_json::to_string(rem).ok()?)
            }
            Self::IdleDetected(ev) => ("timer:idle_detected", serde_json::to_string(ev).ok()?),
            Self::McpDataChanged => ("mcp:data_changed", "null".to_string()),
            Self::SyncDataChanged => ("sync:data_changed", "null".to_string()),
            Self::LiveConflict(payload) => ("live:conflict", serde_json::to_string(payload).ok()?),
            Self::ExtensionDataChanged => ("blocker:extension_changed", "null".to_string()),
        };
        Some(Event::default().event(name).data(data))
    }
}

/// Stream SSE `GET /api/v1/events` con snapshot inicial inmediato y resincronización tras lag.
pub async fn events_stream_handler(
    State(state): State<Arc<WebAppState>>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let (tx, rx) = mpsc::channel::<Result<Event, Infallible>>(64);
    let mut hub_rx = state.events_tx.subscribe();
    let service = Arc::clone(&state.service);

    tokio::spawn(async move {
        let initial = service.snapshot().await;
        if let Some(ev) = WebEvent::TimerState(Box::new(initial)).to_sse_event() {
            if tx.send(Ok(ev)).await.is_err() {
                return;
            }
        }

        loop {
            match hub_rx.recv().await {
                Ok(event) => {
                    if let Some(sse_ev) = event.to_sse_event() {
                        if tx.send(Ok(sse_ev)).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let latest = service.snapshot().await;
                    if let Some(ev) = WebEvent::TimerState(Box::new(latest)).to_sse_event() {
                        if tx.send(Ok(ev)).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    Sse::new(ReceiverStream::new(rx)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}
