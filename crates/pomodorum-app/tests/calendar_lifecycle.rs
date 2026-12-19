use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pomodorum_app::{
    AppService, LogManualSessionCommand, SaveCalendarAccountCommand, UpdateSessionCommand,
};
use pomodorum_calendar::{HttpCalendarConnector, InMemorySecretStore, SystemCalendarConnector};
use pomodorum_domain::{
    BoxFuture, CalendarAccount, CalendarConnector, CalendarProviderKind, Clock, DomainError,
    ExternalCalendarEvent, ExternalEventId, FocusRating, PlatformAdapter, PlatformCapabilities,
    PullCalendarResult, Session, SoundCue,
};
use pomodorum_platform::UuidV7Generator;
use pomodorum_storage::SqliteStorage;
use tempfile::tempdir;
use uuid::Uuid;

struct FakeClock {
    mono: AtomicU64,
    utc: AtomicI64,
}

impl FakeClock {
    fn new(mono: u64, utc: i64) -> Self {
        Self {
            mono: AtomicU64::new(mono),
            utc: AtomicI64::new(utc),
        }
    }
}

impl Clock for FakeClock {
    fn now_monotonic_ms(&self) -> u64 {
        self.mono.load(Ordering::SeqCst)
    }

    fn now_utc_ms(&self) -> i64 {
        self.utc.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct NoopPlat;

impl PlatformAdapter for NoopPlat {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities::default()
    }
    fn set_blocking(&self, _enabled: bool) -> Result<(), DomainError> {
        Ok(())
    }
    fn set_dnd(&self, _enabled: bool) -> Result<(), DomainError> {
        Ok(())
    }
    fn update_tray(&self, _label: &str, _active: bool) -> Result<(), DomainError> {
        Ok(())
    }
    fn notify(&self, _title: &str, _body: &str) -> Result<(), DomainError> {
        Ok(())
    }
    fn play_sound(&self, _cue: SoundCue) -> Result<(), DomainError> {
        Ok(())
    }
}

#[derive(Default)]
struct MockCalendarConnector {
    ops: Mutex<Vec<String>>,
}

impl CalendarConnector for MockCalendarConnector {
    fn pull_events<'a>(
        &'a self,
        account: &'a CalendarAccount,
        _secret: Option<&'a str>,
        _window_start_ms: i64,
        _window_end_ms: i64,
    ) -> BoxFuture<'a, Result<PullCalendarResult, DomainError>> {
        Box::pin(async move {
            Ok(PullCalendarResult {
                not_modified: false,
                discovered_subcalendars: Vec::new(),
                events: vec![ExternalCalendarEvent {
                    id: ExternalEventId(Uuid::now_v7()),
                    account_id: account.id,
                    external_uid: "ext-1".into(),
                    title: "Reunión de diseño".into(),
                    description: String::new(),
                    location: String::new(),
                    meeting_url: None,
                    starts_at_ms: 86_400_000 + 36_000_000,
                    ends_at_ms: 86_400_000 + 39_600_000,
                    all_day: false,
                    color_hex: account.color_hex.clone(),
                    calendar_name: account.display_name.clone(),
                    is_pomodorum_export: false,
                    updated_at_ms: 86_400_000,
                }],
                next_cursor: Some("\"c1\"".into()),
                discovered_calendar_href: None,
            })
        })
    }

    fn upsert_session_event<'a>(
        &'a self,
        _account: &'a CalendarAccount,
        _secret: Option<&'a str>,
        session: &'a Session,
        _category_name: Option<&'a str>,
        _task_title: Option<&'a str>,
        _include_notes: bool,
        _existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<String>, DomainError>> {
        let title = session.intention.clone();
        Box::pin(async move {
            self.ops.lock().unwrap().push(format!("upsert:{title}"));
            Ok(Some("\"etag-v1\"".into()))
        })
    }

    fn delete_session_event<'a>(
        &'a self,
        _account: &'a CalendarAccount,
        _secret: Option<&'a str>,
        external_uid: &'a str,
        _existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), DomainError>> {
        let uid = external_uid.to_string();
        Box::pin(async move {
            self.ops.lock().unwrap().push(format!("delete:{uid}"));
            Ok(())
        })
    }
}

#[tokio::test]
async fn calendar_sync_imports_events_and_auto_exports_session_lifecycle() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let connector = Arc::new(MockCalendarConnector::default());
    let secrets = Arc::new(InMemorySecretStore::new());

    let app = AppService::new(
        Arc::new(FakeClock::new(0, 86_400_000 + 3_600_000)),
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        Arc::new(NoopPlat),
    )
    .with_calendar(storage.clone(), connector.clone(), secrets);

    let mut prefs = app.get_preferences().await.unwrap();
    prefs.calendar_auto_export_focus = true;
    app.update_preferences(prefs).await.unwrap();

    let account = app
        .save_calendar_account(SaveCalendarAccountCommand {
            id: None,
            provider: CalendarProviderKind::CalDav,
            display_name: "Personal".into(),
            endpoint_url: "https://dav.example.com/cal".into(),
            calendar_href: None,
            username: Some("demo".into()),
            secret: Some("app-pass".into()),
            color_hex: "#3DA68A".into(),
            read_enabled: true,
            write_target: true,
        })
        .await
        .unwrap();

    let sync_res = app.sync_calendars_now().await.unwrap();
    assert_eq!(sync_res.synced_accounts, 1);
    assert_eq!(sync_res.imported_events, 1);

    let ext = app
        .list_external_events(86_400_000, 2 * 86_400_000)
        .await
        .unwrap();
    assert_eq!(ext.len(), 1);
    assert_eq!(ext[0].title, "Reunión de diseño");

    let session = app
        .log_manual_session(LogManualSessionCommand {
            category_id: None,
            task_id: None,
            intention: "Bloque de diseño".into(),
            notes: "Checklist listo".into(),
            started_at_ms: 86_400_000 + 10_000,
            duration_mins: 25,
            rating: Some(FocusRating::Focused),
        })
        .await
        .unwrap();

    app.update_session(UpdateSessionCommand {
        session_id: session.id,
        category_id: None,
        task_id: None,
        intention: "Bloque de diseño editado".into(),
        notes: "Notas editadas".into(),
        rating: Some(FocusRating::Focused),
        started_at_ms: None,
        ended_at_ms: None,
        paused_duration_ms: None,
    })
    .await
    .unwrap();

    app.delete_session(session.id).await.unwrap();
    app.delete_calendar_account(account.id).await.unwrap();

    let ops = connector.ops.lock().unwrap();
    assert_eq!(
        *ops,
        vec![
            "upsert:Bloque de diseño".to_string(),
            "upsert:Bloque de diseño editado".to_string(),
            format!("delete:pomodorum-{}@pomodorum.app", session.id.0),
        ]
    );
}

#[tokio::test]
async fn system_native_calendar_discovers_and_auto_exports_to_local_ics() {
    let dir = tempdir().unwrap();
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let connector = Arc::new(HttpCalendarConnector::with_system(
        SystemCalendarConnector::with_base_dir(dir.path()),
    ));
    let secrets = Arc::new(InMemorySecretStore::new());

    let app = AppService::new(
        Arc::new(FakeClock::new(0, 1_797_240_000_000)),
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        Arc::new(NoopPlat),
    )
    .with_calendar(storage.clone(), connector, secrets);

    let discovered = app.discover_system_calendars().await.unwrap();
    let local = discovered
        .into_iter()
        .find(|c| c.id == "system://pomodorum-local")
        .unwrap();

    let mut prefs = app.get_preferences().await.unwrap();
    prefs.calendar_auto_export_focus = true;
    app.update_preferences(prefs).await.unwrap();

    app.save_calendar_account(SaveCalendarAccountCommand {
        id: None,
        provider: CalendarProviderKind::SystemNative,
        display_name: local.name,
        endpoint_url: local.id,
        calendar_href: None,
        username: None,
        secret: None,
        color_hex: local.color_hex,
        read_enabled: true,
        write_target: true,
    })
    .await
    .unwrap();

    app.log_manual_session(LogManualSessionCommand {
        category_id: None,
        task_id: None,
        intention: "Sesión en calendario nativo".into(),
        notes: "Guardado en disco".into(),
        started_at_ms: 1_797_240_000_000,
        duration_mins: 25,
        rating: Some(FocusRating::Focused),
    })
    .await
    .unwrap();

    let ics_path = dir
        .path()
        .join("pomodorum")
        .join("calendars")
        .join("pomodorum.ics");
    let raw = std::fs::read_to_string(&ics_path).unwrap();
    assert!(raw.contains("Sesión en calendario nativo"));
}
