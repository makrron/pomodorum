use pomodorum_domain::DomainError;
use uuid::Uuid;

pub(super) const DAY_MS: i64 = 86_400_000;

pub(super) fn storage_err(err: impl std::fmt::Display) -> DomainError {
    DomainError::Storage(err.to_string())
}

pub(super) fn parse_uuid(raw: &str) -> Result<Uuid, DomainError> {
    Uuid::parse_str(raw).map_err(|e| DomainError::Storage(format!("UUID inválido '{raw}': {e}")))
}
