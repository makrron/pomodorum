//! Conector de calendario nativo del sistema operativo (Nivel 2).
//!
//! - **Linux**: Descubre calendarios EDS (GNOME Calendar), KDE KOrganizer y almacén local
//!   `.ics` en `$XDG_DATA_HOME/pomodorum/calendars/pomodorum.ics`.
//! - **macOS**: Usa EventKit (`EKEventStore`) vía `osascript -l JavaScript` y fallback local `.ics`.
//! - **Windows**: Almacén local `.ics` en `%LOCALAPPDATA%\Pomodorum\calendars\pomodorum.ics`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
#[cfg(target_os = "macos")]
use pomodorum_domain::ExternalCalendarEvent;
use pomodorum_domain::{
    CalendarAccount, DomainError, PullCalendarResult, Session, SystemCalendarInfo,
};

use crate::ics::{parse_ics_events, remove_uid_from_ics_document, upsert_session_in_ics_document};

pub const SYSTEM_ALL_ENDPOINT: &str = "system://all";
pub const SYSTEM_LOCAL_ENDPOINT: &str = "system://pomodorum-local";

#[derive(Clone, Debug, Default)]
pub struct SystemCalendarConnector {
    base_data_dir: Option<PathBuf>,
}

impl SystemCalendarConnector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_base_dir(base_data_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_data_dir: Some(base_data_dir.into()),
        }
    }

    fn resolve_data_dir(&self) -> PathBuf {
        if let Some(dir) = &self.base_data_dir {
            return dir.clone();
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support");
            }
        }
        #[cfg(target_os = "windows")]
        {
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                return PathBuf::from(local);
            }
        }
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg);
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local").join("share");
        }
        std::env::temp_dir()
    }

    fn pomodorum_local_ics_path(&self) -> PathBuf {
        self.resolve_data_dir()
            .join("pomodorum")
            .join("calendars")
            .join("pomodorum.ics")
    }

    fn discover_local_ics_files(&self) -> Vec<(String, String, PathBuf, bool, String)> {
        let base = self.resolve_data_dir();
        let mut found: Vec<(String, String, PathBuf, bool, String)> = Vec::new();

        // 1. Evolution Data Server / GNOME Calendar (~/.local/share/evolution/calendar/*/calendar.ics)
        let eds_dir = base.join("evolution").join("calendar");
        if let Ok(entries) = fs::read_dir(&eds_dir) {
            for entry in entries.flatten() {
                let cal_path = entry.path().join("calendar.ics");
                if cal_path.is_file() {
                    let folder = entry.file_name().to_string_lossy().to_string();
                    let name = if folder == "system" {
                        "Sistema (GNOME / EDS)".to_string()
                    } else {
                        format!("Sistema ({folder})")
                    };
                    found.push((
                        format!("file://{}", cal_path.display()),
                        name,
                        cal_path,
                        true,
                        "Evolution / GNOME Calendar".to_string(),
                    ));
                }
            }
        }

        // 2. Cache EDS (~/.cache/evolution/calendar/*/cache.ics) si existe en HOME
        if self.base_data_dir.is_none() {
            if let Ok(home) = std::env::var("HOME") {
                let cache_dir = PathBuf::from(home)
                    .join(".cache")
                    .join("evolution")
                    .join("calendar");
                if let Ok(entries) = fs::read_dir(&cache_dir) {
                    for entry in entries.flatten() {
                        let cache_ics = entry.path().join("cache.ics");
                        if cache_ics.is_file() {
                            let folder = entry.file_name().to_string_lossy().to_string();
                            found.push((
                                format!("file://{}", cache_ics.display()),
                                format!("Sistema Cache ({folder})"),
                                cache_ics,
                                false,
                                "Evolution Cache (solo lectura)".to_string(),
                            ));
                        }
                    }
                }
            }
        }

        // 3. KDE KOrganizer / local-calendar
        for sub in ["korganizer", "local-calendar"] {
            let dir = base.join(sub);
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() && path.extension().is_some_and(|e| e == "ics") {
                        let stem = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "KDE".to_string());
                        found.push((
                            format!("file://{}", path.display()),
                            format!("KDE ({stem})"),
                            path,
                            true,
                            "KDE / KOrganizer".to_string(),
                        ));
                    }
                }
            }
        }

        found
    }

    pub async fn discover_system_calendars(&self) -> Result<Vec<SystemCalendarInfo>, DomainError> {
        #[cfg(target_os = "macos")]
        {
            if self.base_data_dir.is_none() {
                if let Ok(cals) = macos_discover_eventkit().await {
                    if !cals.is_empty() {
                        return Ok(cals);
                    }
                }
            }
        }

        let mut result = vec![SystemCalendarInfo {
            id: SYSTEM_ALL_ENDPOINT.to_string(),
            name: "Calendarios del sistema (Todos)".to_string(),
            color_hex: "#3DA68A".to_string(),
            writable: true,
            source_hint: "Agregado local + OS".to_string(),
        }];

        for (id, name, _path, writable, hint) in self.discover_local_ics_files() {
            result.push(SystemCalendarInfo {
                id,
                name,
                color_hex: "#5B6EE1".to_string(),
                writable,
                source_hint: hint,
            });
        }

        result.push(SystemCalendarInfo {
            id: SYSTEM_LOCAL_ENDPOINT.to_string(),
            name: "Pomodorum Local (.ics)".to_string(),
            color_hex: "#DF4848".to_string(),
            writable: true,
            source_hint: self.pomodorum_local_ics_path().display().to_string(),
        });

        Ok(result)
    }

    pub async fn pull_events(
        &self,
        account: &CalendarAccount,
        window_start_ms: i64,
        window_end_ms: i64,
    ) -> Result<PullCalendarResult, DomainError> {
        #[cfg(target_os = "macos")]
        {
            if self.base_data_dir.is_none()
                && !account.endpoint_url.starts_with("system://")
                && !account.endpoint_url.starts_with("file://")
            {
                return macos_pull_eventkit(account, window_start_ms, window_end_ms).await;
            }
        }

        let now_ms = Timestamp::now().as_millisecond();
        let mut events = Vec::new();
        let mut seen: HashSet<(String, i64)> = HashSet::new();

        let paths: Vec<(PathBuf, String)> = if account.endpoint_url == SYSTEM_ALL_ENDPOINT {
            let mut list: Vec<(PathBuf, String)> = self
                .discover_local_ics_files()
                .into_iter()
                .map(|(_, name, path, _, _)| (path, name))
                .collect();
            list.push((
                self.pomodorum_local_ics_path(),
                account.display_name.clone(),
            ));
            list
        } else if account.endpoint_url == SYSTEM_LOCAL_ENDPOINT {
            vec![(
                self.pomodorum_local_ics_path(),
                account.display_name.clone(),
            )]
        } else if let Some(path_str) = account.endpoint_url.strip_prefix("file://") {
            vec![(PathBuf::from(path_str), account.display_name.clone())]
        } else {
            vec![(
                PathBuf::from(&account.endpoint_url),
                account.display_name.clone(),
            )]
        };

        for (path, cal_name) in paths {
            if !path.is_file() {
                continue;
            }
            let raw = match fs::read_to_string(&path) {
                Ok(content) => content,
                Err(err) => {
                    tracing::warn!(?path, ?err, "no se pudo leer calendario local");
                    continue;
                }
            };
            let parsed = parse_ics_events(
                &raw,
                account.id,
                &cal_name,
                &account.color_hex,
                window_start_ms,
                window_end_ms,
                now_ms,
            );
            for ev in parsed {
                if seen.insert((ev.external_uid.clone(), ev.starts_at_ms)) {
                    events.push(ev);
                }
            }
        }

        Ok(PullCalendarResult {
            not_modified: false,
            events,
            next_cursor: None,
            discovered_calendar_href: None,
            discovered_subcalendars: Vec::new(),
        })
    }

    fn resolve_writable_ics_path(&self, account: &CalendarAccount) -> PathBuf {
        if account.endpoint_url == SYSTEM_ALL_ENDPOINT
            || account.endpoint_url == SYSTEM_LOCAL_ENDPOINT
        {
            return self.pomodorum_local_ics_path();
        }
        if let Some(path_str) = account.endpoint_url.strip_prefix("file://") {
            return PathBuf::from(path_str);
        }
        self.pomodorum_local_ics_path()
    }

    pub async fn upsert_session_event(
        &self,
        account: &CalendarAccount,
        session: &Session,
        category_name: Option<&str>,
        task_title: Option<&str>,
        include_notes: bool,
    ) -> Result<Option<String>, DomainError> {
        #[cfg(target_os = "macos")]
        {
            if self.base_data_dir.is_none()
                && !account.endpoint_url.starts_with("system://")
                && !account.endpoint_url.starts_with("file://")
            {
                return macos_upsert_eventkit(account, session, category_name, include_notes).await;
            }
        }

        let path = self.resolve_writable_ics_path(account);
        let existing = if path.is_file() {
            fs::read_to_string(&path).unwrap_or_default()
        } else {
            String::new()
        };
        let updated = upsert_session_in_ics_document(
            &existing,
            session,
            category_name,
            task_title,
            include_notes,
        );
        write_atomic(&path, &updated)?;
        Ok(Some(format!("local:{}", session.updated_at_ms)))
    }

    pub async fn delete_session_event(
        &self,
        account: &CalendarAccount,
        external_uid: &str,
    ) -> Result<(), DomainError> {
        #[cfg(target_os = "macos")]
        {
            if self.base_data_dir.is_none()
                && !account.endpoint_url.starts_with("system://")
                && !account.endpoint_url.starts_with("file://")
            {
                return macos_delete_eventkit(account, external_uid).await;
            }
        }

        let path = self.resolve_writable_ics_path(account);
        if !path.is_file() {
            return Ok(());
        }
        let existing = fs::read_to_string(&path)
            .map_err(|e| DomainError::Storage(format!("error leyendo .ics local: {e}")))?;
        let updated = remove_uid_from_ics_document(&existing, external_uid);
        write_atomic(&path, &updated)
    }
}

fn write_atomic(path: &Path, content: &str) -> Result<(), DomainError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| DomainError::Storage(format!("error creando directorio .ics: {e}")))?;
    }
    let tmp = path.with_extension("ics.tmp");
    fs::write(&tmp, content)
        .map_err(|e| DomainError::Storage(format!("error escribiendo .ics temporal: {e}")))?;
    fs::rename(&tmp, path)
        .map_err(|e| DomainError::Storage(format!("error reemplazando .ics: {e}")))?;
    Ok(())
}

#[cfg(target_os = "macos")]
async fn run_jxa(script: &str, args: &[String]) -> Result<String, DomainError> {
    let mut cmd = std::process::Command::new("osascript");
    cmd.arg("-l").arg("JavaScript").arg("-e").arg(script);
    for a in args {
        cmd.arg(a);
    }
    let out = cmd
        .output()
        .map_err(|e| DomainError::Storage(format!("error ejecutando EventKit JXA: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(DomainError::Storage(format!("EventKit error: {stderr}")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(target_os = "macos")]
async fn macos_discover_eventkit() -> Result<Vec<SystemCalendarInfo>, DomainError> {
    let script = r#"
ObjC.import('EventKit');
var store = $.EKEventStore.alloc.init;
var cals = store.calendarsForEntityType($.EKEntityTypeEvent);
var out = [];
for (var i = 0; i < cals.count; i++) {
  var c = cals.objectAtIndex(i);
  out.push({
    id: ObjC.unwrap(c.calendarIdentifier),
    name: ObjC.unwrap(c.title),
    color_hex: '#5B6EE1',
    writable: Boolean(c.allowsContentModifications),
    source_hint: ObjC.unwrap(c.source.title)
  });
}
JSON.stringify(out);
"#;
    let raw = run_jxa(script, &[]).await?;
    serde_json::from_str(&raw)
        .map_err(|e| DomainError::Storage(format!("error parseando calendarios EventKit: {e}")))
}

#[cfg(target_os = "macos")]
async fn macos_pull_eventkit(
    account: &CalendarAccount,
    window_start_ms: i64,
    window_end_ms: i64,
) -> Result<PullCalendarResult, DomainError> {
    let script = r#"
ObjC.import('EventKit');
function run(argv) {
  var calId = argv[0];
  var startSecs = Number(argv[1]) / 1000;
  var endSecs = Number(argv[2]) / 1000;
  var store = $.EKEventStore.alloc.init;
  var cal = store.calendarWithIdentifier(calId);
  var cals = cal ? $.NSArray.arrayWithObject(cal) : store.calendarsForEntityType($.EKEntityTypeEvent);
  var pred = store.predicateForEventsWithStartDateEndDateCalendars(
    $.NSDate.dateWithTimeIntervalSince1970(startSecs),
    $.NSDate.dateWithTimeIntervalSince1970(endSecs),
    cals
  );
  var evs = store.eventsMatchingPredicate(pred);
  var out = [];
  for (var i = 0; i < evs.count; i++) {
    var e = evs.objectAtIndex(i);
    var notes = e.notes ? ObjC.unwrap(e.notes) : '';
    var uid = e.eventIdentifier ? ObjC.unwrap(e.eventIdentifier) : '';
    out.push({
      uid: uid,
      title: e.title ? ObjC.unwrap(e.title) : '(Sin título)',
      description: notes,
      location: e.location ? ObjC.unwrap(e.location) : '',
      starts_at_ms: Math.round(e.startDate.timeIntervalSince1970 * 1000),
      ends_at_ms: Math.round(e.endDate.timeIntervalSince1970 * 1000),
      all_day: Boolean(e.allDay),
      is_pomodorum_export: notes.indexOf('X-POMODORUM-SESSION-ID:') !== -1
    });
  }
  return JSON.stringify(out);
}
"#;
    let raw = run_jxa(
        script,
        &[
            account.endpoint_url.clone(),
            window_start_ms.to_string(),
            window_end_ms.to_string(),
        ],
    )
    .await?;
    let parsed: Vec<serde_json::Value> = serde_json::from_str(&raw)
        .map_err(|e| DomainError::Storage(format!("error parseando eventos EventKit: {e}")))?;
    let now_ms = Timestamp::now().as_millisecond();
    let events = parsed
        .into_iter()
        .map(|v| ExternalCalendarEvent {
            id: pomodorum_domain::ExternalEventId(uuid::Uuid::now_v7()),
            account_id: account.id,
            external_uid: v["uid"].as_str().unwrap_or_default().to_string(),
            title: v["title"].as_str().unwrap_or("(Sin título)").to_string(),
            description: v["description"].as_str().unwrap_or_default().to_string(),
            location: v["location"].as_str().unwrap_or_default().to_string(),
            meeting_url: None,
            starts_at_ms: v["starts_at_ms"].as_i64().unwrap_or(0),
            ends_at_ms: v["ends_at_ms"].as_i64().unwrap_or(0),
            all_day: v["all_day"].as_bool().unwrap_or(false),
            color_hex: account.color_hex.clone(),
            calendar_name: account.display_name.clone(),
            is_pomodorum_export: v["is_pomodorum_export"].as_bool().unwrap_or(false),
            updated_at_ms: now_ms,
        })
        .collect();
    Ok(PullCalendarResult {
        not_modified: false,
        events,
        next_cursor: None,
        discovered_calendar_href: None,
        discovered_subcalendars: Vec::new(),
    })
}

#[cfg(target_os = "macos")]
async fn macos_upsert_eventkit(
    account: &CalendarAccount,
    session: &Session,
    category_name: Option<&str>,
    include_notes: bool,
) -> Result<Option<String>, DomainError> {
    let summary = match category_name.filter(|n| !n.trim().is_empty()) {
        Some(cat) => format!("[{cat}] {}", session.intention.trim()),
        None => session.intention.trim().to_string(),
    };
    let end_ms = session.ended_at_ms.unwrap_or_else(|| {
        session.started_at_ms
            + i64::try_from(session.actual_duration_ms.max(60_000)).unwrap_or(60_000)
    });
    let mut notes = format!("X-POMODORUM-SESSION-ID:{}", session.id.0);
    if include_notes && !session.notes.trim().is_empty() {
        notes.push_str("\n\n");
        notes.push_str(session.notes.trim());
    }
    let script = r#"
ObjC.import('EventKit');
function run(argv) {
  var calId = argv[0];
  var title = argv[1];
  var startSecs = Number(argv[2]) / 1000;
  var endSecs = Number(argv[3]) / 1000;
  var notes = argv[4];
  var store = $.EKEventStore.alloc.init;
  var cal = store.calendarWithIdentifier(calId) || store.defaultCalendarForNewEvents;
  var ev = $.EKEvent.eventWithEventStore(store);
  ev.calendar = cal;
  ev.title = title;
  ev.startDate = $.NSDate.dateWithTimeIntervalSince1970(startSecs);
  ev.endDate = $.NSDate.dateWithTimeIntervalSince1970(endSecs);
  ev.notes = notes;
  store.saveEventSpanCommitError(ev, $.EKSpanThisEvent, true, null);
  return ObjC.unwrap(ev.eventIdentifier);
}
"#;
    let id = run_jxa(
        script,
        &[
            account.endpoint_url.clone(),
            summary,
            session.started_at_ms.to_string(),
            end_ms.to_string(),
            notes,
        ],
    )
    .await?;
    Ok(Some(id))
}

#[cfg(target_os = "macos")]
async fn macos_delete_eventkit(
    _account: &CalendarAccount,
    _external_uid: &str,
) -> Result<(), DomainError> {
    Ok(())
}
