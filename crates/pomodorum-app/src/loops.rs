use std::sync::Arc;
use std::time::Duration;

use crate::AppService;

/// Lanza un bucle de ticks de 250 ms en segundo plano mientras viva `AppService`.
pub fn spawn_tick_loop(service: Arc<AppService>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(250));
        loop {
            interval.tick().await;
            if let Err(err) = service.tick().await {
                tracing::error!(?err, "error en tick loop");
            }
        }
    })
}

/// Lanza un bucle periódico en segundo plano para sincronizar calendarios externos y exportaciones.
pub fn spawn_calendar_sync_loop(service: Arc<AppService>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(600));
        loop {
            interval.tick().await;
            if let Err(err) = service.sync_calendars_now().await {
                tracing::warn!(?err, "error en calendar sync loop");
            }
        }
    })
}

/// Lanza un bucle periódico cada 20 s para evaluar y disparar avisos de eventos próximos.
pub fn spawn_event_reminder_loop(service: Arc<AppService>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            interval.tick().await;
            if let Err(err) = service.check_upcoming_event_reminders().await {
                tracing::warn!(?err, "error en event reminder loop");
            }
        }
    })
}

/// Lanza un bucle periódico cada 5 s para detectar inactividad durante sesiones de enfoque.
pub fn spawn_idle_monitor_loop(service: Arc<AppService>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            if let Err(err) = service.check_idle().await {
                tracing::warn!(?err, "error en idle monitor loop");
            }
        }
    })
}

/// Lanza un bucle watcher cada 2 s para cerrar aplicaciones bloqueadas y notificar durante `Focusing`.
pub fn spawn_app_watcher_loop(service: Arc<AppService>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            if let Err(err) = service.enforce_active_app_blocks().await {
                tracing::warn!(?err, "error en app watcher loop");
            }
        }
    })
}

/// Lanza un bucle periódico cada 30 min para garantizar el backup diario aunque la app quede abierta tras medianoche.
pub fn spawn_daily_backup_loop(service: Arc<AppService>) -> tokio::task::JoinHandle<()> {
    spawn_daily_backup_loop_with_interval(service, Duration::from_secs(30 * 60))
}

/// Variante parametrizable del bucle de respaldo diario (útil para tests sin esperas largas).
pub fn spawn_daily_backup_loop_with_interval(
    service: Arc<AppService>,
    period: Duration,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if let Err(err) = service.ensure_daily_backup().await {
                tracing::warn!(?err, "error en daily backup loop");
            }
        }
    })
}
