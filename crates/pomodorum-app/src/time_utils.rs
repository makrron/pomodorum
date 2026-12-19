use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use pomodorum_domain::{shift_iso_date, validate_agenda_date, DomainError};

pub(crate) fn utc_datetime_from_ms(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(ms)
        .single()
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
}

pub(crate) fn date_iso_in_tz(ms: i64, tz: Tz) -> String {
    utc_datetime_from_ms(ms)
        .with_timezone(&tz)
        .format("%Y-%m-%d")
        .to_string()
}

pub(crate) fn date_and_hm_in_tz(ms: i64, tz: Tz) -> (String, u32, u32) {
    let dt = utc_datetime_from_ms(ms).with_timezone(&tz);
    (
        dt.format("%Y-%m-%d").to_string(),
        dt.format("%H").to_string().parse().unwrap_or(12),
        dt.format("%M").to_string().parse().unwrap_or(0),
    )
}

pub(crate) fn format_rfc3339_in_tz(ms: i64, tz: Tz) -> String {
    utc_datetime_from_ms(ms).with_timezone(&tz).to_rfc3339()
}

pub(crate) fn resolve_hhmm_in_tz(
    iso_date: &str,
    hour: u32,
    min: u32,
    tz: Tz,
) -> Result<i64, DomainError> {
    let date = NaiveDate::parse_from_str(iso_date, "%Y-%m-%d")
        .map_err(|_| DomainError::InvalidAgendaDate(iso_date.to_string()))?;
    let time = NaiveTime::from_hms_opt(hour, min, 0)
        .ok_or_else(|| DomainError::InvalidPlanDocument(format!("hora inválida {hour}:{min}")))?;
    let naive = NaiveDateTime::new(date, time);
    let resolved = tz
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| tz.from_local_datetime(&naive).latest())
        .map(|dt| dt.timestamp_millis())
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive).timestamp_millis());
    Ok(resolved)
}

pub(crate) fn day_bounds_in_tz(iso_date: &str, tz: Tz) -> Result<(i64, i64), DomainError> {
    let start = resolve_hhmm_in_tz(iso_date, 0, 0, tz)?;
    let next_iso = shift_iso_date(iso_date, 1)?;
    let end = resolve_hhmm_in_tz(&next_iso, 0, 0, tz)?;
    Ok((start, end))
}

pub(crate) fn parse_iso_datetime_in_tz(raw: &str, tz: Tz) -> Result<i64, String> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.timestamp_millis());
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            let ms = tz
                .from_local_datetime(&naive)
                .earliest()
                .or_else(|| tz.from_local_datetime(&naive).latest())
                .map(|dt| dt.timestamp_millis())
                .unwrap_or_else(|| Utc.from_utc_datetime(&naive).timestamp_millis());
            return Ok(ms);
        }
    }
    if let Ok(valid_date) = validate_agenda_date(trimmed) {
        return resolve_hhmm_in_tz(&valid_date, 0, 0, tz).map_err(|e| e.to_string());
    }
    Err(format!(
        "fecha/hora '{raw}' inválida; usa ISO 8601 (p. ej. 2026-12-14T09:30:00+01:00)"
    ))
}

pub(crate) fn local_date_and_hm_from_ms(ms: i64) -> (String, u32, u32) {
    let utc_dt = utc_datetime_from_ms(ms);
    let local_dt = utc_dt.with_timezone(&Local);
    (
        local_dt.format("%Y-%m-%d").to_string(),
        local_dt.format("%H").to_string().parse().unwrap_or(12),
        local_dt.format("%M").to_string().parse().unwrap_or(0),
    )
}

pub(crate) fn local_hhmm_to_ms(iso_date: &str, hour: u32, min: u32) -> i64 {
    let Ok(date) = NaiveDate::parse_from_str(iso_date, "%Y-%m-%d") else {
        return 0;
    };
    let Some(time) = NaiveTime::from_hms_opt(hour, min, 0) else {
        return 0;
    };
    let naive = NaiveDateTime::new(date, time);
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&naive).latest())
        .map(|dt| dt.timestamp_millis())
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive).timestamp_millis())
}
