use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use pomodorum_domain::{shift_iso_date, validate_agenda_date, DomainError};

pub(crate) fn utc_timestamp_from_ms(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH)
}

pub(crate) fn date_iso_in_tz(ms: i64, tz: &TimeZone) -> String {
    utc_timestamp_from_ms(ms)
        .to_zoned_datetime(tz.clone())
        .date()
        .to_string()
}

pub(crate) fn date_and_hm_in_tz(ms: i64, tz: &TimeZone) -> (String, u32, u32) {
    let dt = utc_timestamp_from_ms(ms).to_zoned_datetime(tz.clone());
    (
        dt.date().to_string(),
        u32::try_from(dt.hour()).unwrap_or(12),
        u32::try_from(dt.minute()).unwrap_or(0),
    )
}

pub(crate) fn format_rfc3339_in_tz(ms: i64, tz: &TimeZone) -> String {
    utc_timestamp_from_ms(ms)
        .to_zoned_datetime(tz.clone())
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

fn resolve_naive_in_tz(naive: DateTime, tz: &TimeZone) -> i64 {
    tz.to_ambiguous_zoned_datetime(naive)
        .compatible()
        .map(|z| z.timestamp().as_millisecond())
        .unwrap_or_else(|_| {
            naive
                .to_zoned_datetime(TimeZone::UTC)
                .map(|z| z.timestamp().as_millisecond())
                .unwrap_or(0)
        })
}

pub(crate) fn resolve_hhmm_in_tz(
    iso_date: &str,
    hour: u32,
    min: u32,
    tz: &TimeZone,
) -> Result<i64, DomainError> {
    let date: Date = iso_date
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(iso_date.to_string()))?;
    let h = i8::try_from(hour)
        .map_err(|_| DomainError::InvalidPlanDocument(format!("hora inválida {hour}:{min}")))?;
    let m = i8::try_from(min)
        .map_err(|_| DomainError::InvalidPlanDocument(format!("hora inválida {hour}:{min}")))?;
    let time = Time::new(h, m, 0, 0)
        .map_err(|_| DomainError::InvalidPlanDocument(format!("hora inválida {hour}:{min}")))?;
    Ok(resolve_naive_in_tz(date.to_datetime(time), tz))
}

pub(crate) fn day_bounds_in_tz(iso_date: &str, tz: &TimeZone) -> Result<(i64, i64), DomainError> {
    let start = resolve_hhmm_in_tz(iso_date, 0, 0, tz)?;
    let next_iso = shift_iso_date(iso_date, 1)?;
    let end = resolve_hhmm_in_tz(&next_iso, 0, 0, tz)?;
    Ok((start, end))
}

pub(crate) fn parse_iso_datetime_in_tz(raw: &str, tz: &TimeZone) -> Result<i64, String> {
    let trimmed = raw.trim();
    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return Ok(ts.as_millisecond());
    }
    if let Ok(naive) = trimmed.parse::<DateTime>() {
        return Ok(resolve_naive_in_tz(naive, tz));
    }
    if let Ok(valid_date) = validate_agenda_date(trimmed) {
        return resolve_hhmm_in_tz(&valid_date, 0, 0, tz).map_err(|e| e.to_string());
    }
    Err(format!(
        "fecha/hora '{raw}' inválida; usa ISO 8601 (p. ej. 2026-12-14T09:30:00+01:00)"
    ))
}

pub(crate) fn local_date_and_hm_from_ms(ms: i64) -> (String, u32, u32) {
    let local_tz = TimeZone::system();
    date_and_hm_in_tz(ms, &local_tz)
}

pub(crate) fn local_hhmm_to_ms(iso_date: &str, hour: u32, min: u32) -> i64 {
    let local_tz = TimeZone::system();
    resolve_hhmm_in_tz(iso_date, hour, min, &local_tz).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_resolves_datetimes_across_timezones() {
        let madrid = TimeZone::get("Europe/Madrid").expect("Europe/Madrid tz");
        // 2026-12-15T09:30:00+01:00 == 2026-12-15T08:30:00Z
        let ms = resolve_hhmm_in_tz("2026-12-15", 9, 30, &madrid).expect("valid hhmm");
        assert_eq!(date_iso_in_tz(ms, &madrid), "2026-12-15");
        assert_eq!(date_and_hm_in_tz(ms, &madrid), ("2026-12-15".into(), 9, 30));
        assert_eq!(
            format_rfc3339_in_tz(ms, &madrid),
            "2026-12-15T09:30:00+01:00"
        );

        let (start, end) = day_bounds_in_tz("2026-12-15", &madrid).expect("day bounds");
        assert_eq!(end - start, 86_400_000);
        assert!(ms >= start && ms < end);

        assert_eq!(
            parse_iso_datetime_in_tz("2026-12-15T09:30:00+01:00", &madrid),
            Ok(ms)
        );
        assert_eq!(
            parse_iso_datetime_in_tz("2026-12-15T09:30:00", &madrid),
            Ok(ms)
        );
        assert_eq!(parse_iso_datetime_in_tz("2026-12-15", &madrid), Ok(start));
        assert!(parse_iso_datetime_in_tz("not-a-date", &madrid).is_err());
        assert!(resolve_hhmm_in_tz("bad-date", 9, 0, &madrid).is_err());
        assert!(resolve_hhmm_in_tz("2026-12-15", 25, 0, &madrid).is_err());
        assert!(resolve_hhmm_in_tz("2026-12-15", 9, 75, &madrid).is_err());

        let local_ms = local_hhmm_to_ms("2026-12-15", 10, 15);
        assert!(local_ms > 0);
        let (local_iso, hh, mm) = local_date_and_hm_from_ms(local_ms);
        assert_eq!(local_iso, "2026-12-15");
        assert_eq!((hh, mm), (10, 15));
        assert_eq!(local_hhmm_to_ms("invalid", 10, 15), 0);
    }
}
