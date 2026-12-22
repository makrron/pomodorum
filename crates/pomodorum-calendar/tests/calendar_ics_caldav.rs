use pomodorum_calendar::{
    build_session_vevent, normalize_calendar_url, parse_ics_events, HttpCalendarConnector,
    InMemorySecretStore,
};
use pomodorum_domain::{
    CalendarAccount, CalendarAccountId, CalendarConnector, CalendarProviderKind,
    CalendarSubcalendar, FocusRating, SecretStore, Session, SessionId, SessionKind, SessionStatus,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

#[test]
fn parses_ics_recurrence_all_day_and_pomodorum_roundtrip() {
    let acc_id = CalendarAccountId(Uuid::now_v7());
    let sample_ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:all-day-1@example.com\r\n\
DTSTART;VALUE=DATE:20261214\r\n\
SUMMARY:Sprint Planning\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:daily-standup@example.com\r\n\
DTSTART:20261214T090000Z\r\n\
DTEND:20261214T093000Z\r\n\
RRULE:FREQ=DAILY;COUNT=3\r\n\
EXDATE:20261215T090000Z\r\n\
SUMMARY:Daily\r\n\
DESCRIPTION:Join https://meet.google.com/abc-defg-hij\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    // Window: 2026-12-13T00:00:00Z .. 2026-12-18T00:00:00Z
    let win_start = 1_797_120_000_000_i64;
    let win_end = 1_797_552_000_000_i64;
    let events = parse_ics_events(
        sample_ics, acc_id, "Work", "#5B6EE1", win_start, win_end, win_start,
    );

    assert_eq!(events.len(), 3); // 1 all-day + 2 occurrences (1 excluded by EXDATE)
    assert!(events
        .iter()
        .any(|e| e.all_day && e.title == "Sprint Planning"));
    let dailies: Vec<_> = events.iter().filter(|e| e.title == "Daily").collect();
    assert_eq!(dailies.len(), 2);
    assert_eq!(
        dailies[0].meeting_url.as_deref(),
        Some("https://meet.google.com/abc-defg-hij")
    );

    let session = Session {
        id: SessionId(Uuid::now_v7()),
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "Escribir módulo ICS".into(),
        notes: "Validado RRULE y EXDATE".into(),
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

    let task_id = pomodorum_domain::TaskId(Uuid::now_v7());
    let mut session_with_task = session.clone();
    session_with_task.task_id = Some(task_id);
    let exported_with_task = build_session_vevent(
        &session_with_task,
        Some("Session"),
        Some("Completar calendario"),
        true,
    );
    assert!(exported_with_task.contains("Tarea: Completar calendario"));
    assert!(exported_with_task.contains(&format!("X-POMODORUM-TASK-ID:{}", task_id.0)));

    let exported_ics = build_session_vevent(&session, Some("Session"), None, true);
    let reparsed = parse_ics_events(
        &exported_ics,
        acc_id,
        "Work",
        "#5B6EE1",
        win_start,
        win_end,
        win_start,
    );
    assert_eq!(reparsed.len(), 1);
    assert!(reparsed[0].is_pomodorum_export);
    assert_eq!(reparsed[0].title, "[Session] Escribir módulo ICS");
}

#[test]
fn normalizes_webcal_and_rejects_public_http() {
    assert_eq!(
        normalize_calendar_url("webcal://example.com/cal.ics").unwrap(),
        "https://example.com/cal.ics"
    );
    assert!(normalize_calendar_url("http://my-server.local:5232/user/cal").is_ok());
    assert!(normalize_calendar_url("http://public.example.com/cal.ics").is_err());
}

#[test]
fn in_memory_secret_store_crud() {
    let store = InMemorySecretStore::new();
    assert_eq!(store.get_secret("k1").unwrap(), None);
    store.set_secret("k1", "app-password").unwrap();
    assert_eq!(
        store.get_secret("k1").unwrap().as_deref(),
        Some("app-password")
    );
    store.delete_secret("k1").unwrap();
    assert_eq!(store.get_secret("k1").unwrap(), None);
}

#[tokio::test]
async fn http_connector_handles_ics_etag_and_caldav_put_delete() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        for idx in 0..4 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0_u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);

            let resp = if req.starts_with("GET /feed.ics") {
                if req.contains("if-none-match: \"v1\"") || req.contains("If-None-Match: \"v1\"") {
                    "HTTP/1.1 304 Not Modified\r\nContent-Length: 0\r\n\r\n".to_string()
                } else {
                    let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:ev-1\r\nDTSTART:20261214T100000Z\r\nDTEND:20261214T110000Z\r\nSUMMARY:Review\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
                    format!(
                        "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Type: text/calendar\r\nContent-Length: {}\r\n\r\n{}",
                        ics.len(),
                        ics
                    )
                }
            } else if req.starts_with("PUT /cal/") {
                "HTTP/1.1 201 Created\r\nETag: \"etag-1\"\r\nContent-Length: 0\r\n\r\n".to_string()
            } else if req.starts_with("DELETE /cal/") {
                "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n".to_string()
            } else {
                panic!("unexpected request #{idx}: {req}");
            };
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let connector = HttpCalendarConnector::new();
    let acc_id = CalendarAccountId(Uuid::now_v7());
    let feed_acc = CalendarAccount {
        id: acc_id,
        provider: CalendarProviderKind::IcsFeed,
        display_name: "Feed".into(),
        endpoint_url: format!("http://{addr}/feed.ics"),
        calendar_href: None,
        username: None,
        color_hex: "#DF4848".into(),
        read_enabled: true,
        write_target: false,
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

    let res1 = connector
        .pull_events(&feed_acc, None, win_start, win_end)
        .await
        .unwrap();
    assert!(!res1.not_modified);
    assert_eq!(res1.events.len(), 1);
    assert_eq!(res1.next_cursor.as_deref(), Some("\"v1\""));

    let mut feed_acc_cached = feed_acc.clone();
    feed_acc_cached.sync_cursor = res1.next_cursor;
    let res2 = connector
        .pull_events(&feed_acc_cached, None, win_start, win_end)
        .await
        .unwrap();
    assert!(res2.not_modified);

    let caldav_acc = CalendarAccount {
        id: acc_id,
        provider: CalendarProviderKind::CalDav,
        display_name: "CalDAV".into(),
        endpoint_url: format!("http://{addr}/cal"),
        calendar_href: Some("/cal".into()),
        username: Some("demo".into()),
        color_hex: "#3DA68A".into(),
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

    let sid = SessionId(Uuid::now_v7());
    let session = Session {
        id: sid,
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "CalDAV PUT".into(),
        notes: String::new(),
        focus_rating: None,
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 1_797_240_000_000,
        ended_at_ms: Some(1_797_241_500_000),
        updated_at_ms: 1_797_241_500_000,
        deleted_at_ms: None,
    };

    let etag = connector
        .upsert_session_event(&caldav_acc, Some("pass"), &session, None, None, true, None)
        .await
        .unwrap();
    assert_eq!(etag.as_deref(), Some("\"etag-1\""));

    let uid = format!("pomodorum-{}@pomodorum.app", sid.0);
    connector
        .delete_session_event(&caldav_acc, Some("pass"), &uid, etag.as_deref())
        .await
        .unwrap();

    server.await.unwrap();
}

#[tokio::test]
async fn caldav_discovers_principal_home_set_and_vevent_collection() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        for _ in 0..4 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0_u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");

            let (status, body) = if first_line.starts_with("PROPFIND / ") {
                (
                    "207 Multi-Status",
                    r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/</D:href>
    <D:propstat>
      <D:prop>
        <D:current-user-principal><D:href>/principals/alice/</D:href></D:current-user-principal>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#,
                )
            } else if first_line.starts_with("PROPFIND /principals/alice/ ") {
                (
                    "207 Multi-Status",
                    r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:response>
    <D:href>/principals/alice/</D:href>
    <D:propstat>
      <D:prop>
        <C:calendar-home-set><D:href>/calendars/alice/</D:href></C:calendar-home-set>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#,
                )
            } else if first_line.starts_with("PROPFIND /calendars/alice/ ") {
                (
                    "207 Multi-Status",
                    r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:response>
    <D:href>/calendars/alice/</D:href>
    <D:propstat>
      <D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/calendars/alice/inbox/</D:href>
    <D:propstat>
      <D:prop><D:resourcetype><D:collection/><C:schedule-inbox/></D:resourcetype></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/calendars/alice/tasks/</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
        <C:supported-calendar-component-set><C:comp name="VTODO"/></C:supported-calendar-component-set>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/calendars/alice/work/</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
        <C:supported-calendar-component-set><C:comp name="VEVENT"/></C:supported-calendar-component-set>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#,
                )
            } else if first_line.starts_with("REPORT /calendars/alice/work/ ") {
                (
                    "207 Multi-Status",
                    r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:response>
    <D:href>/calendars/alice/work/ev1.ics</D:href>
    <D:propstat>
      <D:prop>
        <C:calendar-data>BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:ev1@work
DTSTART:20261214T100000Z
DTEND:20261214T110000Z
SUMMARY:Architecture Sync
END:VEVENT
END:VCALENDAR</C:calendar-data>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#,
                )
            } else if first_line.starts_with("REPORT / ") {
                ("403 Forbidden", "Forbidden")
            } else {
                panic!("unexpected CalDAV request: {first_line}");
            };

            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/xml; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let connector = HttpCalendarConnector::new();
    let acc = CalendarAccount {
        id: CalendarAccountId(Uuid::now_v7()),
        provider: CalendarProviderKind::CalDav,
        display_name: "Alice CalDAV".into(),
        endpoint_url: format!("http://{addr}/"),
        calendar_href: None,
        username: Some("alice".into()),
        color_hex: "#5B6EE1".into(),
        read_enabled: true,
        write_target: false,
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
    let res = connector
        .pull_events(&acc, Some("app-pw"), win_start, win_end)
        .await
        .unwrap();

    assert_eq!(res.events.len(), 1);
    assert_eq!(res.events[0].title, "Architecture Sync");
    assert_eq!(
        res.discovered_calendar_href.as_deref(),
        Some(format!("http://{addr}/calendars/alice/work/").as_str())
    );

    server.await.unwrap();
}

#[tokio::test]
async fn caldav_follows_well_known_redirect_and_rejects_ics_feed_url() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0_u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            let has_auth = req.to_ascii_lowercase().contains("authorization: basic ");

            let resp = if first_line.starts_with("PROPFIND / ") {
                "HTTP/1.1 301 Moved Permanently\r\nLocation: /dav/cal/\r\nContent-Length: 0\r\n\r\n"
                    .to_string()
            } else if first_line.starts_with("PROPFIND /dav/cal/ ") {
                assert!(has_auth, "redirect must preserve Authorization header");
                let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:response>
    <D:href>/dav/cal/</D:href>
    <D:propstat>
      <D:prop><D:resourcetype><D:collection/><C:calendar/></D:resourcetype></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#;
                format!(
                    "HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{}",
                    xml.len(),
                    xml
                )
            } else if first_line.starts_with("REPORT /dav/cal/ ") {
                assert!(has_auth);
                let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"></D:multistatus>"#;
                format!(
                    "HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{}",
                    xml.len(),
                    xml
                )
            } else {
                panic!("unexpected request: {first_line}");
            };

            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let connector = HttpCalendarConnector::new();
    let acc = CalendarAccount {
        id: CalendarAccountId(Uuid::now_v7()),
        provider: CalendarProviderKind::CalDav,
        display_name: "Redirected CalDAV".into(),
        endpoint_url: format!("http://{addr}/"),
        calendar_href: None,
        username: Some("alice".into()),
        color_hex: "#3DA68A".into(),
        read_enabled: true,
        write_target: false,
        subcalendars: Vec::new(),
        sync_cursor: None,
        last_synced_at_ms: None,
        last_error: None,
        created_at_ms: 0,
        updated_at_ms: 0,
        deleted_at_ms: None,
    };

    let res = connector
        .pull_events(&acc, Some("pw"), 1_797_120_000_000, 1_797_552_000_000)
        .await
        .unwrap();
    assert_eq!(
        res.discovered_calendar_href.as_deref(),
        Some(format!("http://{addr}/dav/cal/").as_str())
    );
    server.await.unwrap();

    let ics_as_caldav = CalendarAccount {
        endpoint_url: "https://calendar.google.com/calendar/ical/abc/basic.ics".into(),
        ..acc
    };
    let err = connector
        .pull_events(&ics_as_caldav, None, 1_797_120_000_000, 1_797_552_000_000)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Feed ICS / Webcal"));
}

#[tokio::test]
async fn caldav_decodes_xml_crlf_refs_and_syncs_all_subcalendars() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        for _ in 0..4 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0_u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");

            let body = if first_line.starts_with("PROPFIND / ") {
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:response>
    <D:href>/</D:href>
    <D:propstat>
      <D:prop><C:calendar-home-set><D:href>/cal/</D:href></C:calendar-home-set></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#
            } else if first_line.starts_with("PROPFIND /cal/ ") {
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:A="http://apple.com/ns/ical/">
  <D:response>
    <D:href>/cal/home/</D:href>
    <D:propstat>
      <D:prop>
        <D:displayname>Personal</D:displayname>
        <D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
        <A:calendar-color>#DF4848FF</A:calendar-color>
        <C:supported-calendar-component-set><C:comp name="VEVENT"/></C:supported-calendar-component-set>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/cal/work/</D:href>
    <D:propstat>
      <D:prop>
        <D:displayname>Trabajo</D:displayname>
        <D:resourcetype><D:collection/><C:calendar/></D:resourcetype>
        <A:calendar-color>#3DA68AFF</A:calendar-color>
        <C:supported-calendar-component-set><C:comp name="VEVENT"/></C:supported-calendar-component-set>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#
            } else if first_line.starts_with("REPORT /cal/home/ ") {
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"></D:multistatus>"#
            } else if first_line.starts_with("REPORT /cal/work/ ") {
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<D:multistatus xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">\n  <D:response>\n    <D:href>/cal/work/ev.ics</D:href>\n    <D:propstat>\n      <D:prop>\n        <C:calendar-data>BEGIN:VCALENDAR&#13;\nVERSION:2.0&#13;\nBEGIN:VEVENT&#13;\nUID:crlf-ev&#13;\nDTSTART:20261214T100000Z&#13;\nDTEND:20261214T110000Z&#13;\nSUMMARY:iCloud Sync&#13;\nEND:VEVENT&#13;\nEND:VCALENDAR&#13;\n</C:calendar-data>\n      </D:prop>\n      <D:status>HTTP/1.1 200 OK</D:status>\n    </D:propstat>\n  </D:response>\n</D:multistatus>"
            } else {
                panic!("unexpected request: {first_line}");
            };

            let resp = format!(
                "HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let connector = HttpCalendarConnector::new();
    let acc = CalendarAccount {
        id: CalendarAccountId(Uuid::now_v7()),
        provider: CalendarProviderKind::CalDav,
        display_name: "iCloud".into(),
        endpoint_url: format!("http://{addr}/"),
        calendar_href: Some(format!("http://{addr}/cal/home/")),
        username: Some("alice".into()),
        color_hex: "#5B6EE1".into(),
        read_enabled: true,
        write_target: false,
        subcalendars: Vec::new(),
        sync_cursor: None,
        last_synced_at_ms: None,
        last_error: None,
        created_at_ms: 0,
        updated_at_ms: 0,
        deleted_at_ms: None,
    };

    let res = connector
        .pull_events(&acc, Some("pw"), 1_797_120_000_000, 1_797_552_000_000)
        .await
        .unwrap();
    assert_eq!(res.events.len(), 1);
    assert_eq!(res.events[0].title, "iCloud Sync");
    assert_eq!(res.events[0].calendar_name, "Trabajo");
    assert_eq!(res.events[0].color_hex, "#3DA68A");
    assert_eq!(res.discovered_subcalendars.len(), 2);

    server.await.unwrap();

    // Si un subcalendario está deshabilitado, pull_caldav conserva enabled=false y no lo consulta
    let acc_filtered = CalendarAccount {
        subcalendars: vec![
            CalendarSubcalendar {
                href: format!("http://{addr}/cal/home/"),
                display_name: "Personal".into(),
                color_hex: "#DF4848".into(),
                enabled: true,
            },
            CalendarSubcalendar {
                href: format!("http://{addr}/cal/work/"),
                display_name: "Trabajo".into(),
                color_hex: "#3DA68A".into(),
                enabled: false,
            },
        ],
        ..acc
    };
    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let server2 = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut sock, _) = listener2.accept().await.unwrap();
            let mut buf = vec![0_u8; 8192];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            assert!(
                !first_line.starts_with("REPORT /cal/work/ "),
                "disabled subcalendar must not be queried"
            );
            let body = if first_line.starts_with("PROPFIND / ") {
                r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:response><D:href>/</D:href><D:propstat><D:prop><C:calendar-home-set><D:href>/cal/</D:href></C:calendar-home-set></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>"#
            } else if first_line.starts_with("PROPFIND /cal/ ") {
                r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:response><D:href>/cal/home/</D:href><D:propstat><D:prop><D:displayname>Personal</D:displayname><D:resourcetype><D:collection/><C:calendar/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response><D:response><D:href>/cal/work/</D:href><D:propstat><D:prop><D:displayname>Trabajo</D:displayname><D:resourcetype><D:collection/><C:calendar/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>"#
            } else {
                r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:"></D:multistatus>"#
            };
            let resp = format!("HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{}", body.len(), body);
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });
    let acc_filtered = CalendarAccount {
        endpoint_url: format!("http://{addr2}/"),
        subcalendars: acc_filtered
            .subcalendars
            .into_iter()
            .map(|mut s| {
                s.href = s.href.replace(&addr.to_string(), &addr2.to_string());
                s
            })
            .collect(),
        ..acc_filtered
    };
    let res2 = connector
        .pull_events(
            &acc_filtered,
            Some("pw"),
            1_797_120_000_000,
            1_797_552_000_000,
        )
        .await
        .unwrap();
    assert!(res2.events.is_empty());
    assert!(!res2.discovered_subcalendars[1].enabled);
    server2.await.unwrap();
}

#[test]
fn expands_long_running_daily_and_yearly_rrules_into_2026_window() {
    let acc_id = CalendarAccountId(Uuid::now_v7());
    let sample_ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:old-daily@example.com\r\n\
DTSTART:20200101T080000Z\r\n\
DTEND:20200101T081500Z\r\n\
RRULE:FREQ=DAILY\r\n\
SUMMARY:Morning Standup\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:old-yearly@example.com\r\n\
DTSTART;VALUE=DATE:20211214\r\n\
RRULE:FREQ=YEARLY\r\n\
SUMMARY:Annual Review\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    // Window: 2026-12-14T00:00:00Z .. 2026-12-15T00:00:00Z
    let win_start = 1_797_206_400_000_i64;
    let win_end = 1_797_292_800_000_i64;
    let events = parse_ics_events(
        sample_ics, acc_id, "Cal", "#5B6EE1", win_start, win_end, win_start,
    );
    assert!(events.iter().any(|e| e.title == "Morning Standup"));
    assert!(events.iter().any(|e| e.title == "Annual Review"));
}

#[test]
fn preserves_madrid_wall_clock_time_across_summer_to_winter_dst() {
    let acc_id = CalendarAccountId(Uuid::now_v7());
    // Created in September (CEST = UTC+2) at 17:40 - 19:10 Europe/Madrid
    let sample_ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:madrid-dst@example.com\r\n\
DTSTART;TZID=Europe/Madrid:20260915T174000\r\n\
DTEND;TZID=Europe/Madrid:20260915T191000\r\n\
RRULE:FREQ=WEEKLY;BYDAY=TU\r\n\
SUMMARY:Clase de Piano\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    // Window covering Tuesday 2026-12-15 (CET = UTC+1)
    // 2026-12-15T00:00:00Z = 1_797_292_800_000
    let win_start = 1_797_292_800_000_i64;
    let win_end = win_start + 86_400_000;
    let events = parse_ics_events(
        sample_ics, acc_id, "iCloud", "#5B6EE1", win_start, win_end, win_start,
    );

    assert_eq!(events.len(), 1);
    // 17:40 CET (+01:00) == 16:40:00Z; 19:10 CET (+01:00) == 18:10:00Z
    let expected_start = win_start + (16 * 60 + 40) * 60_000;
    let expected_end = win_start + (18 * 60 + 10) * 60_000;
    assert_eq!(events[0].starts_at_ms, expected_start);
    assert_eq!(events[0].ends_at_ms, expected_end);
}

#[test]
fn handles_named_tzids_and_recurrence_id_overrides() {
    let acc_id = CalendarAccountId(Uuid::now_v7());
    let sample_ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:ny-call@example.com\r\n\
DTSTART;TZID=America/New_York:20261215T090000\r\n\
DTEND;TZID=America/New_York:20261215T093000\r\n\
SUMMARY:NY Sync\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:weekly-series@example.com\r\n\
DTSTART;TZID=/apple/Europe/Madrid:20261208T100000\r\n\
DTEND;TZID=/apple/Europe/Madrid:20261208T110000\r\n\
RRULE:FREQ=WEEKLY;COUNT=3\r\n\
SUMMARY:Weekly Review\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:weekly-series@example.com\r\n\
RECURRENCE-ID;TZID=/apple/Europe/Madrid:20261215T100000\r\n\
DTSTART;TZID=/apple/Europe/Madrid:20261215T120000\r\n\
DTEND;TZID=/apple/Europe/Madrid:20261215T130000\r\n\
SUMMARY:Weekly Review (Moved)\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:weekly-series@example.com\r\n\
RECURRENCE-ID;TZID=/apple/Europe/Madrid:20261222T100000\r\n\
STATUS:CANCELLED\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    // Window: 2026-12-14T00:00:00Z .. 2026-12-23T00:00:00Z
    let win_start = 1_797_206_400_000_i64;
    let win_end = win_start + 9 * 86_400_000;
    let events = parse_ics_events(
        sample_ics, acc_id, "Cal", "#3DA68A", win_start, win_end, win_start,
    );

    // 1. NY Sync at 09:00 EST (UTC-5) = 14:00Z on 2026-12-15
    let ny = events.iter().find(|e| e.title == "NY Sync").unwrap();
    let dec15_midnight_z = 1_797_292_800_000_i64;
    assert_eq!(ny.starts_at_ms, dec15_midnight_z + 14 * 3_600_000);

    // 2. Weekly series: Dec 15 was moved to 12:00 CET (11:00Z), Dec 22 was cancelled
    let series: Vec<_> = events
        .iter()
        .filter(|e| e.external_uid == "weekly-series@example.com")
        .collect();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].title, "Weekly Review (Moved)");
    assert_eq!(series[0].starts_at_ms, dec15_midnight_z + 11 * 3_600_000);
}

#[test]
fn resolves_windows_and_nested_tzids_plus_weekly_byday_and_monthly_rrules() {
    let acc_id = CalendarAccountId(Uuid::now_v7());
    let sample_ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz@example.com\r\n\
DTSTART;TZID=\"Romance Standard Time\":20261215T100000\r\n\
DTEND;TZID=\"Romance Standard Time\":20261215T103000\r\n\
SUMMARY:Paris Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-2@example.com\r\n\
DTSTART;TZID=\"W. Europe Standard Time\":20261215T110000\r\n\
DTEND;TZID=\"W. Europe Standard Time\":20261215T113000\r\n\
SUMMARY:Berlin Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-3@example.com\r\n\
DTSTART;TZID=\"Central European Standard Time\":20261215T120000\r\n\
DTEND;TZID=\"Central European Standard Time\":20261215T123000\r\n\
SUMMARY:Budapest Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-4@example.com\r\n\
DTSTART;TZID=\"GMT Standard Time\":20261215T130000\r\n\
DTEND;TZID=\"GMT Standard Time\":20261215T133000\r\n\
SUMMARY:London Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-5@example.com\r\n\
DTSTART;TZID=\"Eastern Standard Time\":20261215T090000\r\n\
DTEND;TZID=\"Eastern Standard Time\":20261215T093000\r\n\
SUMMARY:EST Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-6@example.com\r\n\
DTSTART;TZID=\"Central Standard Time\":20261215T090000\r\n\
DTEND;TZID=\"Central Standard Time\":20261215T093000\r\n\
SUMMARY:CST Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-7@example.com\r\n\
DTSTART;TZID=\"Mountain Standard Time\":20261215T090000\r\n\
DTEND;TZID=\"Mountain Standard Time\":20261215T093000\r\n\
SUMMARY:MST Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-8@example.com\r\n\
DTSTART;TZID=\"Pacific Standard Time\":20261215T090000\r\n\
DTEND;TZID=\"Pacific Standard Time\":20261215T093000\r\n\
SUMMARY:PST Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:win-tz-9@example.com\r\n\
DTSTART;TZID=UTC:20261215T140000\r\n\
DTEND;TZID=UTC:20261215T143000\r\n\
SUMMARY:UTC Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:nested-tz@example.com\r\n\
DTSTART;TZID=/libical/America/Argentina/Buenos_Aires:20261215T100000\r\n\
DTEND;TZID=/libical/America/Argentina/Buenos_Aires:20261215T103000\r\n\
SUMMARY:BA Call\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:byday-all@example.com\r\n\
DTSTART:20261214T080000Z\r\n\
DTEND:20261214T083000Z\r\n\
RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;COUNT=7\r\n\
SUMMARY:Daily Standup via ByDay\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:monthly-sync@example.com\r\n\
DTSTART:20261115T160000Z\r\n\
DTEND:20261115T163000Z\r\n\
RRULE:FREQ=MONTHLY;COUNT=3\r\n\
SUMMARY:Monthly Sync\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    // Window: 2026-12-14T00:00:00Z .. 2026-12-21T00:00:00Z
    let win_start = 1_797_206_400_000_i64;
    let win_end = win_start + 7 * 86_400_000;
    let events = parse_ics_events(
        sample_ics, acc_id, "Cal", "#3DA68A", win_start, win_end, win_start,
    );

    for title in [
        "Paris Call",
        "Berlin Call",
        "Budapest Call",
        "London Call",
        "EST Call",
        "CST Call",
        "MST Call",
        "PST Call",
        "UTC Call",
        "BA Call",
        "Monthly Sync",
    ] {
        assert!(
            events.iter().any(|e| e.title == title),
            "expected event '{title}' to be parsed"
        );
    }
    let standups = events
        .iter()
        .filter(|e| e.title == "Daily Standup via ByDay")
        .count();
    assert_eq!(standups, 7);
}
