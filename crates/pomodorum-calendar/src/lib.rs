//! # `pomodorum-calendar`
//!
//! Conectores de lectura y escritura de calendarios para **Pomodorum**:
//! - Suscripciones ICS / Webcal (con ETag, `RRULE`, `EXDATE` y detección de enlaces de reunión).
//! - Cliente CalDAV bidireccional (RFC 4791) para lectura y exportación de sesiones completadas.
//! - Conector de calendario nativo del sistema operativo (Linux EDS/KOrganizer/local, macOS EventKit, Windows).
//! - Almacenamiento de secretos aislado de SQLite y del `sync_outbox`.

pub mod caldav;
pub mod ics;
pub mod secrets;
pub mod system;

pub use caldav::{normalize_calendar_url, HttpCalendarConnector, NoopCalendarConnector};
pub use ics::{
    build_session_vevent, build_session_vevent_block, parse_ics_events,
    remove_uid_from_ics_document, upsert_session_in_ics_document,
};
pub use secrets::{InMemorySecretStore, LocalFileSecretStore};
pub use system::SystemCalendarConnector;
