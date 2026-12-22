//! Parser y generador RFC 5545 (iCalendar) puro para eventos externos y sesiones Pomodorum.

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, DateTime, Weekday};
use jiff::fmt::strtime;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use pomodorum_domain::{
    CalendarAccountId, ExternalCalendarEvent, ExternalEventId, FocusRating, Session, SessionKind,
};
use uuid::Uuid;

const DAY_MS: i64 = 86_400_000;
const MAX_RRULE_INSTANCES: usize = 500;

/// Despliega líneas RFC 5545 (CRLF/LF seguido de espacio o tabulación).
pub fn unfold_ics_lines(raw: &str) -> Vec<String> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<String> = Vec::new();
    for line in normalized.split('\n') {
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')) {
            if let Some(last) = out.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        out.push(line.to_string());
    }
    out
}

fn unescape_ics_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some('n') | Some('N') => {
                    chars.next();
                    out.push('\n');
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                Some(',') => {
                    chars.next();
                    out.push(',');
                }
                Some(';') => {
                    chars.next();
                    out.push(';');
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape_ics_text(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('\r', "")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

type IcsProperty = (String, Vec<(String, String)>, String);

fn parse_property_line(line: &str) -> Option<IcsProperty> {
    let colon_idx = line.find(':')?;
    let left = &line[..colon_idx];
    let value = &line[colon_idx + 1..];
    let mut parts = left.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let mut params = Vec::new();
    for part in parts {
        if let Some((k, v)) = part.split_once('=') {
            params.push((
                k.trim().to_ascii_uppercase(),
                v.trim().trim_matches('"').to_string(),
            ));
        }
    }
    Some((name, params, value.to_string()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum IcsTz {
    Utc,
    Local,
    Named(TimeZone),
}

impl IcsTz {
    fn resolve_ms(&self, naive: DateTime) -> Option<i64> {
        match self {
            IcsTz::Utc => naive
                .to_zoned_datetime(TimeZone::UTC)
                .ok()
                .map(|z| z.timestamp().as_millisecond()),
            IcsTz::Local => TimeZone::system()
                .to_ambiguous_zoned_datetime(naive)
                .compatible()
                .ok()
                .map(|z| z.timestamp().as_millisecond()),
            IcsTz::Named(tz) => tz
                .to_ambiguous_zoned_datetime(naive)
                .compatible()
                .ok()
                .map(|z| z.timestamp().as_millisecond()),
        }
    }
}

#[derive(Clone, Debug)]
struct ParsedIcsDateTime {
    epoch_ms: i64,
    naive: DateTime,
    tz: IcsTz,
    all_day: bool,
}

fn resolve_tzid(raw: &str) -> Option<TimeZone> {
    let cleaned = raw.trim().trim_matches('"');
    if cleaned.is_empty() {
        return None;
    }
    if let Ok(tz) = TimeZone::get(cleaned) {
        return Some(tz);
    }

    // Apple / libical prefixes like /freeassociation.sourceforge.net/Europe/Madrid
    let parts: Vec<&str> = cleaned.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 2 {
        let last2 = format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        if let Ok(tz) = TimeZone::get(&last2) {
            return Some(tz);
        }
    }
    if parts.len() >= 3 {
        let last3 = format!(
            "{}/{}/{}",
            parts[parts.len() - 3],
            parts[parts.len() - 2],
            parts[parts.len() - 1]
        );
        if let Ok(tz) = TimeZone::get(&last3) {
            return Some(tz);
        }
    }

    match cleaned.to_ascii_lowercase().as_str() {
        "utc" | "gmt" | "z" | "etc/utc" | "co-ordinated universal time" => Some(TimeZone::UTC),
        "romance standard time" => TimeZone::get("Europe/Paris").ok(),
        "w. europe standard time" => TimeZone::get("Europe/Berlin").ok(),
        "central european standard time" => TimeZone::get("Europe/Budapest").ok(),
        "gmt standard time" => TimeZone::get("Europe/London").ok(),
        "eastern standard time" => TimeZone::get("America/New_York").ok(),
        "central standard time" => TimeZone::get("America/Chicago").ok(),
        "mountain standard time" => TimeZone::get("America/Denver").ok(),
        "pacific standard time" => TimeZone::get("America/Los_Angeles").ok(),
        _ => None,
    }
}

fn parse_ics_datetime(value: &str, params: &[(String, String)]) -> Option<ParsedIcsDateTime> {
    let val = value.trim();
    let is_date_param = params
        .iter()
        .any(|(k, v)| k == "VALUE" && v.eq_ignore_ascii_case("DATE"));

    if is_date_param || (val.len() == 8 && val.chars().all(|c| c.is_ascii_digit())) {
        let date: Date = strtime::parse("%Y%m%d", val).ok()?.to_date().ok()?;
        let naive = date.at(0, 0, 0, 0);
        let tz = IcsTz::Local;
        return Some(ParsedIcsDateTime {
            epoch_ms: tz.resolve_ms(naive)?,
            naive,
            tz,
            all_day: true,
        });
    }

    if let Some(utc_str) = val.strip_suffix('Z') {
        let naive = strtime::parse("%Y%m%dT%H%M%S", utc_str)
            .ok()?
            .to_datetime()
            .ok()?;
        let tz = IcsTz::Utc;
        return Some(ParsedIcsDateTime {
            epoch_ms: tz.resolve_ms(naive)?,
            naive,
            tz,
            all_day: false,
        });
    }

    if let Ok(broken) = strtime::parse("%Y%m%dT%H%M%S", val) {
        let naive = broken.to_datetime().ok()?;
        let tzid = params
            .iter()
            .find(|(k, _)| k == "TZID")
            .map(|(_, v)| v.as_str());
        let tz = match tzid.and_then(resolve_tzid) {
            Some(named) => IcsTz::Named(named),
            None => IcsTz::Local,
        };
        return Some(ParsedIcsDateTime {
            epoch_ms: tz.resolve_ms(naive)?,
            naive,
            tz,
            all_day: false,
        });
    }

    None
}

fn parse_ics_duration_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let s = s.strip_prefix('P')?;
    let mut total_ms: i64 = 0;
    let mut num_buf = String::new();
    let mut in_time = false;
    for ch in s.chars() {
        if ch == 'T' {
            in_time = true;
            continue;
        }
        if ch.is_ascii_digit() {
            num_buf.push(ch);
            continue;
        }
        let val: i64 = num_buf.parse().ok()?;
        num_buf.clear();
        match (in_time, ch) {
            (false, 'W') => total_ms += val * 7 * DAY_MS,
            (false, 'D') => total_ms += val * DAY_MS,
            (true, 'H') => total_ms += val * 3_600_000,
            (true, 'M') => total_ms += val * 60_000,
            (true, 'S') => total_ms += val * 1000,
            _ => {}
        }
    }
    Some(total_ms)
}

fn extract_meeting_url(
    explicit_url: Option<&str>,
    location: &str,
    description: &str,
) -> Option<String> {
    if let Some(u) = explicit_url.filter(|s| s.starts_with("http")) {
        return Some(u.trim().to_string());
    }
    for haystack in [location, description] {
        for token in haystack.split_whitespace() {
            let clean = token.trim_matches(|c: char| {
                matches!(c, '<' | '>' | '"' | '\'' | ',' | ';' | ')' | ']')
            });
            if (clean.starts_with("https://") || clean.starts_with("http://"))
                && (clean.contains("meet.google.com")
                    || clean.contains("zoom.us")
                    || clean.contains("teams.microsoft.com")
                    || clean.contains("webex.com")
                    || clean.contains("jitsi"))
            {
                return Some(clean.to_string());
            }
        }
    }
    None
}

#[derive(Default)]
struct RawVevent {
    uid: String,
    summary: String,
    description: String,
    location: String,
    url: Option<String>,
    status: Option<String>,
    start: Option<ParsedIcsDateTime>,
    end: Option<ParsedIcsDateTime>,
    duration_ms: Option<i64>,
    rrule: Option<String>,
    exdates_ms: HashSet<i64>,
    recurrence_id_ms: Option<i64>,
    pomodorum_session_id: Option<String>,
}

fn parse_weekday(code: &str) -> Option<Weekday> {
    match code {
        "MO" => Some(Weekday::Monday),
        "TU" => Some(Weekday::Tuesday),
        "WE" => Some(Weekday::Wednesday),
        "TH" => Some(Weekday::Thursday),
        "FR" => Some(Weekday::Friday),
        "SA" => Some(Weekday::Saturday),
        "SU" => Some(Weekday::Sunday),
        _ => None,
    }
}

fn expand_rrule_starts(
    start: &ParsedIcsDateTime,
    rrule: &str,
    exdates: &HashSet<i64>,
    window_start_ms: i64,
    window_end_ms: i64,
) -> Vec<i64> {
    let mut freq = "";
    let mut interval: i64 = 1;
    let mut count: Option<usize> = None;
    let mut until_ms: Option<i64> = None;
    let mut by_days: Vec<Weekday> = Vec::new();

    for part in rrule.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            match k.trim().to_ascii_uppercase().as_str() {
                "FREQ" => freq = v.trim(),
                "INTERVAL" => {
                    interval = v.trim().parse::<i64>().unwrap_or(1).max(1);
                }
                "COUNT" => {
                    count = v.trim().parse::<usize>().ok();
                }
                "UNTIL" => {
                    if let Some(parsed) = parse_ics_datetime(v.trim(), &[]) {
                        until_ms = Some(parsed.epoch_ms);
                    }
                }
                "BYDAY" => {
                    for code in v.split(',') {
                        let trimmed = code.trim();
                        let suffix = trimmed
                            .get(trimmed.len().saturating_sub(2)..)
                            .unwrap_or(trimmed);
                        if let Some(wd) = parse_weekday(suffix) {
                            by_days.push(wd);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let start_date = start.naive.date();
    let start_time = start.naive.time();
    let mut occurrences = Vec::new();

    match freq {
        "DAILY" => {
            let mut idx: i64 = if count.is_none() && start.epoch_ms < window_start_ms - 2 * DAY_MS {
                ((window_start_ms - 2 * DAY_MS - start.epoch_ms) / (interval * DAY_MS)).max(0)
            } else {
                0
            };
            let mut steps: usize = 0;
            while occurrences.len() < MAX_RRULE_INSTANCES && steps < 100_000 {
                steps += 1;
                if let Some(c) = count {
                    if idx >= i64::try_from(c).unwrap_or(i64::MAX) {
                        break;
                    }
                }
                let Some(date) = idx
                    .checked_mul(interval)
                    .and_then(|d| start_date.checked_add(d.days()).ok())
                else {
                    break;
                };
                let Some(candidate) = start.tz.resolve_ms(date.to_datetime(start_time)) else {
                    idx += 1;
                    continue;
                };
                if let Some(u) = until_ms {
                    if candidate > u {
                        break;
                    }
                }
                if candidate > window_end_ms {
                    break;
                }
                if candidate >= window_start_ms - 7 * DAY_MS && !exdates.contains(&candidate) {
                    occurrences.push(candidate);
                }
                idx += 1;
            }
        }
        "WEEKLY" => {
            let target_days = if by_days.is_empty() {
                vec![start_date.weekday()]
            } else {
                by_days
            };
            let monday_offset = i64::from(start_date.weekday().to_monday_zero_offset());
            let Ok(monday) = start_date.checked_sub(monday_offset.days()) else {
                return occurrences;
            };
            let mut week_idx: i64 = if count.is_none()
                && start.epoch_ms < window_start_ms - 8 * DAY_MS
            {
                ((window_start_ms - 8 * DAY_MS - start.epoch_ms) / (interval * 7 * DAY_MS)).max(0)
            } else {
                0
            };
            let mut generated: usize = 0;
            let mut week_steps: usize = 0;
            while occurrences.len() < MAX_RRULE_INSTANCES && week_steps < 20_000 {
                week_steps += 1;
                let Some(week_monday) = week_idx
                    .checked_mul(interval)
                    .and_then(|w| monday.checked_add(w.weeks()).ok())
                else {
                    break;
                };
                if let Some(week_start_ms) =
                    start.tz.resolve_ms(week_monday.to_datetime(start_time))
                {
                    if week_start_ms > window_end_ms + 7 * DAY_MS {
                        break;
                    }
                }
                for offset in 0..7_i64 {
                    let Ok(candidate_date) = week_monday.checked_add(offset.days()) else {
                        continue;
                    };
                    if candidate_date < start_date {
                        continue;
                    }
                    if !target_days.contains(&candidate_date.weekday()) {
                        continue;
                    }
                    let Some(candidate) =
                        start.tz.resolve_ms(candidate_date.to_datetime(start_time))
                    else {
                        continue;
                    };
                    if let Some(u) = until_ms {
                        if candidate > u {
                            return occurrences;
                        }
                    }
                    if let Some(c) = count {
                        if generated >= c {
                            return occurrences;
                        }
                    }
                    generated += 1;
                    if candidate > window_end_ms {
                        return occurrences;
                    }
                    if !exdates.contains(&candidate) && candidate >= window_start_ms - 7 * DAY_MS {
                        occurrences.push(candidate);
                    }
                }
                week_idx += 1;
            }
        }
        "MONTHLY" => {
            let mut idx: i64 = 0;
            while occurrences.len() < MAX_RRULE_INSTANCES && idx < 2_400 {
                if let Some(c) = count {
                    if idx >= i64::try_from(c).unwrap_or(i64::MAX) {
                        break;
                    }
                }
                let months = i32::try_from(idx * interval).unwrap_or(i32::MAX);
                let next_date = start_date.checked_add(months.months()).ok();
                let Some(d) = next_date else {
                    break;
                };
                let Some(candidate) = start.tz.resolve_ms(d.to_datetime(start_time)) else {
                    idx += 1;
                    continue;
                };
                if let Some(u) = until_ms {
                    if candidate > u {
                        break;
                    }
                }
                if candidate > window_end_ms {
                    break;
                }
                if candidate >= window_start_ms - 31 * DAY_MS && !exdates.contains(&candidate) {
                    occurrences.push(candidate);
                }
                idx += 1;
            }
        }
        "YEARLY" => {
            let mut idx: i64 = 0;
            while occurrences.len() < MAX_RRULE_INSTANCES && idx < 250 {
                if let Some(c) = count {
                    if idx >= i64::try_from(c).unwrap_or(i64::MAX) {
                        break;
                    }
                }
                let months = i32::try_from(idx * interval * 12).unwrap_or(i32::MAX);
                let next_date = start_date.checked_add(months.months()).ok();
                let Some(d) = next_date else {
                    break;
                };
                let Some(candidate) = start.tz.resolve_ms(d.to_datetime(start_time)) else {
                    idx += 1;
                    continue;
                };
                if let Some(u) = until_ms {
                    if candidate > u {
                        break;
                    }
                }
                if candidate > window_end_ms {
                    break;
                }
                if candidate >= window_start_ms - 31 * DAY_MS && !exdates.contains(&candidate) {
                    occurrences.push(candidate);
                }
                idx += 1;
            }
        }
        _ => {
            if !exdates.contains(&start.epoch_ms) {
                occurrences.push(start.epoch_ms);
            }
        }
    }

    occurrences
}

/// Parsea un calendario `.ics` y devuelve los eventos dentro de `[window_start_ms, window_end_ms]`.
pub fn parse_ics_events(
    raw_ics: &str,
    account_id: CalendarAccountId,
    calendar_name: &str,
    color_hex: &str,
    window_start_ms: i64,
    window_end_ms: i64,
    now_utc_ms: i64,
) -> Vec<ExternalCalendarEvent> {
    let lines = unfold_ics_lines(raw_ics);
    let mut raw_events: Vec<RawVevent> = Vec::new();
    let mut current: Option<RawVevent> = None;

    for line in lines {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            current = Some(RawVevent::default());
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VEVENT") {
            if let Some(ev) = current.take() {
                raw_events.push(ev);
            }
            continue;
        }

        let Some(ref mut ev) = current else {
            continue;
        };
        let Some((name, params, value)) = parse_property_line(&line) else {
            continue;
        };
        match name.as_str() {
            "UID" => ev.uid = value.trim().to_string(),
            "SUMMARY" => ev.summary = unescape_ics_text(&value),
            "DESCRIPTION" => ev.description = unescape_ics_text(&value),
            "LOCATION" => ev.location = unescape_ics_text(&value),
            "URL" => ev.url = Some(value.trim().to_string()),
            "STATUS" => ev.status = Some(value.trim().to_string()),
            "DTSTART" => {
                ev.start = parse_ics_datetime(&value, &params);
            }
            "DTEND" => {
                ev.end = parse_ics_datetime(&value, &params);
            }
            "DURATION" => {
                ev.duration_ms = parse_ics_duration_ms(&value);
            }
            "RRULE" => ev.rrule = Some(value.trim().to_string()),
            "EXDATE" => {
                for item in value.split(',') {
                    if let Some(parsed) = parse_ics_datetime(item.trim(), &params) {
                        ev.exdates_ms.insert(parsed.epoch_ms);
                    }
                }
            }
            "RECURRENCE-ID" => {
                ev.recurrence_id_ms = parse_ics_datetime(&value, &params).map(|p| p.epoch_ms);
            }
            "X-POMODORUM-SESSION-ID" => {
                ev.pomodorum_session_id = Some(value.trim().to_string());
            }
            _ => {}
        }
    }

    let mut override_exdates: HashMap<String, HashSet<i64>> = HashMap::new();
    for ev in &raw_events {
        if !ev.uid.is_empty() {
            if let Some(rec_ms) = ev.recurrence_id_ms {
                override_exdates
                    .entry(ev.uid.clone())
                    .or_default()
                    .insert(rec_ms);
            }
        }
    }

    let mut events = Vec::new();
    for mut ev in raw_events {
        if ev
            .status
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("CANCELLED"))
        {
            continue;
        }
        let Some(start) = ev.start else {
            continue;
        };

        if ev.recurrence_id_ms.is_none() && !ev.uid.is_empty() {
            if let Some(extra) = override_exdates.get(&ev.uid) {
                ev.exdates_ms.extend(extra.iter().copied());
            }
        }

        let dur_ms = ev
            .end
            .map(|end| {
                (end.epoch_ms - start.epoch_ms).max(if start.all_day { DAY_MS } else { 60_000 })
            })
            .or(ev.duration_ms)
            .unwrap_or(if start.all_day { DAY_MS } else { 30 * 60_000 });

        let starts = if let Some(rule) = ev.rrule.as_deref() {
            expand_rrule_starts(&start, rule, &ev.exdates_ms, window_start_ms, window_end_ms)
        } else if ev.exdates_ms.contains(&start.epoch_ms) {
            Vec::new()
        } else {
            vec![start.epoch_ms]
        };

        let uid = if ev.uid.is_empty() {
            Uuid::now_v7().to_string()
        } else {
            ev.uid.clone()
        };
        let meeting_url = extract_meeting_url(ev.url.as_deref(), &ev.location, &ev.description);
        let is_pomodorum_export = ev.pomodorum_session_id.is_some()
            || uid.starts_with("pomodorum-") && uid.ends_with("@pomodorum.app");

        for occ_start in starts {
            let occ_end = occ_start + dur_ms;
            if occ_end <= window_start_ms || occ_start >= window_end_ms {
                continue;
            }
            events.push(ExternalCalendarEvent {
                id: ExternalEventId(Uuid::now_v7()),
                account_id,
                external_uid: uid.clone(),
                title: if ev.summary.is_empty() {
                    "(Sin título)".to_string()
                } else {
                    ev.summary.clone()
                },
                description: ev.description.clone(),
                location: ev.location.clone(),
                meeting_url: meeting_url.clone(),
                starts_at_ms: occ_start,
                ends_at_ms: occ_end,
                all_day: start.all_day,
                color_hex: color_hex.to_string(),
                calendar_name: calendar_name.to_string(),
                is_pomodorum_export,
                updated_at_ms: now_utc_ms,
            });
        }
    }

    events
}

fn format_utc_ics(ms: i64) -> String {
    let ts = Timestamp::from_millisecond(ms).unwrap_or_else(|_| Timestamp::now());
    ts.strftime("%Y%m%dT%H%M%SZ").to_string()
}

/// Genera el bloque `BEGIN:VEVENT` .. `END:VEVENT` RFC 5545 para una sesión de Pomodorum.
pub fn build_session_vevent_block(
    session: &Session,
    category_name: Option<&str>,
    task_title: Option<&str>,
    include_notes: bool,
) -> String {
    let uid = format!("pomodorum-{}@pomodorum.app", session.id.0);
    let end_ms = session.ended_at_ms.unwrap_or_else(|| {
        session.started_at_ms
            + i64::try_from(session.actual_duration_ms.max(60_000)).unwrap_or(60_000)
    });

    let base_title = if session.intention.trim().is_empty() {
        match session.kind {
            SessionKind::Focus => "Focus Session".to_string(),
            SessionKind::ShortBreak => "Descanso corto".to_string(),
            SessionKind::LongBreak => "Descanso largo".to_string(),
        }
    } else {
        session.intention.trim().to_string()
    };

    let summary = match category_name.filter(|n| !n.trim().is_empty()) {
        Some(cat) if session.kind == SessionKind::Focus => format!("[{cat}] {base_title}"),
        _ => base_title,
    };

    let mut desc_parts = Vec::new();
    if let Some(tt) = task_title
        .map(str::trim)
        .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case(session.intention.trim()))
    {
        desc_parts.push(format!("Tarea: {tt}"));
    }
    if let Some(rating) = session.focus_rating {
        let label = match rating {
            FocusRating::Focused => "Foco: Enfocado ↑",
            FocusRating::Neutral => "Foco: Neutral →",
            FocusRating::Distracted => "Foco: Distraído ↓",
        };
        desc_parts.push(label.to_string());
    }
    if include_notes && !session.notes.trim().is_empty() {
        desc_parts.push(session.notes.trim().to_string());
    }
    let description = desc_parts.join("\n\n");

    let mut lines = vec![
        "BEGIN:VEVENT".to_string(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{}", format_utc_ics(session.updated_at_ms)),
        format!("DTSTART:{}", format_utc_ics(session.started_at_ms)),
        format!("DTEND:{}", format_utc_ics(end_ms)),
        format!("SUMMARY:{}", escape_ics_text(&summary)),
        format!("X-POMODORUM-SESSION-ID:{}", session.id.0),
    ];

    if !description.is_empty() {
        lines.push(format!("DESCRIPTION:{}", escape_ics_text(&description)));
    }
    if let Some(tid) = session.task_id {
        lines.push(format!("X-POMODORUM-TASK-ID:{}", tid.0));
    }
    if let Some(cat) = category_name.filter(|n| !n.trim().is_empty()) {
        lines.push(format!("CATEGORIES:{}", escape_ics_text(cat)));
    }

    lines.push("END:VEVENT".to_string());
    lines.join("\r\n")
}

/// Genera un documento `VCALENDAR` RFC 5545 para exportar una sesión de Pomodorum.
pub fn build_session_vevent(
    session: &Session,
    category_name: Option<&str>,
    task_title: Option<&str>,
    include_notes: bool,
) -> String {
    let block = build_session_vevent_block(session, category_name, task_title, include_notes);
    [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Pomodorum//Focus Timer//ES",
        "CALSCALE:GREGORIAN",
        &block,
        "END:VCALENDAR",
    ]
    .join("\r\n")
        + "\r\n"
}

fn filter_ics_document_excluding_uid(
    existing_ics: &str,
    target_uid: &str,
    session_id: Option<&str>,
) -> String {
    let normalized = existing_ics.replace("\r\n", "\n").replace('\r', "\n");
    let mut kept_lines: Vec<String> = Vec::new();
    let mut in_vevent = false;
    let mut current_block: Vec<String> = Vec::new();

    for line in normalized.split('\n') {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_vevent = true;
            current_block.clear();
            current_block.push(line.to_string());
            continue;
        }
        if in_vevent {
            current_block.push(line.to_string());
            if trimmed.eq_ignore_ascii_case("END:VEVENT") {
                let matches_uid = current_block.iter().any(|l| {
                    let t = l.trim();
                    t.strip_prefix("UID:")
                        .is_some_and(|v| v.trim() == target_uid)
                        || session_id.is_some_and(|sid| {
                            t.strip_prefix("X-POMODORUM-SESSION-ID:")
                                .is_some_and(|v| v.trim() == sid)
                        })
                });
                if !matches_uid {
                    kept_lines.extend(current_block.iter().cloned());
                }
                current_block.clear();
                in_vevent = false;
            }
            continue;
        }
        if !trimmed.is_empty() {
            kept_lines.push(line.to_string());
        }
    }

    if in_vevent {
        kept_lines.extend(current_block);
    }

    kept_lines.join("\r\n")
}

/// Inserta o actualiza una sesión en un documento `.ics` multi-evento existente.
pub fn upsert_session_in_ics_document(
    existing_ics: &str,
    session: &Session,
    category_name: Option<&str>,
    task_title: Option<&str>,
    include_notes: bool,
) -> String {
    let target_uid = format!("pomodorum-{}@pomodorum.app", session.id.0);
    let sid_str = session.id.0.to_string();
    let block = build_session_vevent_block(session, category_name, task_title, include_notes);

    if existing_ics.trim().is_empty() {
        return build_session_vevent(session, category_name, task_title, include_notes);
    }

    let cleaned = filter_ics_document_excluding_uid(existing_ics, &target_uid, Some(&sid_str));
    let mut out_lines: Vec<String> = cleaned.split("\r\n").map(ToString::to_string).collect();

    if let Some(end_idx) = out_lines
        .iter()
        .rposition(|l| l.trim().eq_ignore_ascii_case("END:VCALENDAR"))
    {
        out_lines.insert(end_idx, block);
        out_lines.join("\r\n") + "\r\n"
    } else {
        build_session_vevent(session, category_name, task_title, include_notes)
    }
}

/// Elimina un `VEVENT` por `UID` de un documento `.ics` preservando el resto de eventos.
pub fn remove_uid_from_ics_document(existing_ics: &str, external_uid: &str) -> String {
    if existing_ics.trim().is_empty() {
        return String::new();
    }
    let cleaned = filter_ics_document_excluding_uid(existing_ics, external_uid, None);
    if cleaned.is_empty() {
        String::new()
    } else {
        cleaned + "\r\n"
    }
}
