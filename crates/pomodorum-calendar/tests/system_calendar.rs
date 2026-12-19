use std::fs;

use pomodorum_calendar::{HttpCalendarConnector, SystemCalendarConnector};
use pomodorum_domain::{
    CalendarAccount, CalendarAccountId, CalendarConnector, CalendarProviderKind, FocusRating,
    Session, SessionId, SessionKind, SessionStatus,
};
use tempfile::tempdir;
use uuid::Uuid;

#[tokio::test]
async fn discovers_system_calendars_and_reads_writes_deletes_atomic_ics() {
    let dir = tempdir().unwrap();
    let eds_cal = dir
        .path()
        .join("evolution")
        .join("calendar")
        .join("system")
        .join("calendar.ics");
    fs::create_dir_all(eds_cal.parent().unwrap()).unwrap();
    fs::write(
        &eds_cal,
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:native-1\r\nDTSTART:20261214T090000Z\r\nDTEND:20261214T094500Z\r\nSUMMARY:Evento nativo EDS\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    )
    .unwrap();

    let connector =
        HttpCalendarConnector::with_system(SystemCalendarConnector::with_base_dir(dir.path()));

    let discovered = connector.discover_system_calendars().await.unwrap();
    assert!(discovered.iter().any(|c| c.id == "system://all"));
    assert!(discovered
        .iter()
        .any(|c| c.id == "system://pomodorum-local"));
    assert!(discovered
        .iter()
        .any(|c| c.name.contains("GNOME / EDS") && c.writable));

    let eds_account = CalendarAccount {
        id: CalendarAccountId(Uuid::now_v7()),
        provider: CalendarProviderKind::SystemNative,
        display_name: "Sistema (GNOME / EDS)".into(),
        endpoint_url: format!("file://{}", eds_cal.display()),
        calendar_href: None,
        username: None,
        color_hex: "#5B6EE1".into(),
        read_enabled: true,
        write_target: true,
        subcalendars: Vec::new(),
        sync_cursor: None,
        last_synced_at_ms: None,
        last_error: None,
        created_at_ms: 0,
        updated_at_ms: 0,
        deleted_at_ms: None,
    };

    let win_start = 1_797_120_000_000_i64;
    let win_end = 1_797_552_000_000_i64;

    let pulled = connector
        .pull_events(&eds_account, None, win_start, win_end)
        .await
        .unwrap();
    assert_eq!(pulled.events.len(), 1);
    assert_eq!(pulled.events[0].title, "Evento nativo EDS");
    assert!(!pulled.events[0].is_pomodorum_export);

    let sid = SessionId(Uuid::now_v7());
    let mut session = Session {
        id: sid,
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "Implementar Nivel 2".into(),
        notes: "Exportado al calendario del sistema".into(),
        focus_rating: Some(FocusRating::Focused),
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 1_797_240_000_000,
        ended_at_ms: Some(1_797_241_500_000),
        updated_at_ms: 1_797_241_500_000,
        deleted_at_ms: None,
    };

    connector
        .upsert_session_event(
            &eds_account,
            None,
            &session,
            Some("Session"),
            None,
            true,
            None,
        )
        .await
        .unwrap();

    // Editar la misma sesión no debe duplicar VEVENT
    session.intention = "Implementar Nivel 2 (actualizado)".into();
    session.updated_at_ms += 1_000;
    connector
        .upsert_session_event(
            &eds_account,
            None,
            &session,
            Some("Session"),
            None,
            true,
            None,
        )
        .await
        .unwrap();

    let after_upsert = connector
        .pull_events(&eds_account, None, win_start, win_end)
        .await
        .unwrap();
    assert_eq!(after_upsert.events.len(), 2);
    let exported = after_upsert
        .events
        .iter()
        .find(|e| e.is_pomodorum_export)
        .unwrap();
    assert_eq!(
        exported.title,
        "[Session] Implementar Nivel 2 (actualizado)"
    );

    let uid = format!("pomodorum-{}@pomodorum.app", sid.0);
    connector
        .delete_session_event(&eds_account, None, &uid, None)
        .await
        .unwrap();

    let after_delete = connector
        .pull_events(&eds_account, None, win_start, win_end)
        .await
        .unwrap();
    assert_eq!(after_delete.events.len(), 1);
    assert_eq!(after_delete.events[0].title, "Evento nativo EDS");
}
