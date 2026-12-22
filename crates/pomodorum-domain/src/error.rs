//! Errores de dominio tipados de Pomodorum.

use thiserror::Error;

/// Errores de negocio e invariantes del núcleo de Pomodorum.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    /// Transición de estado no permitida en la máquina de estados del temporizador.
    #[error("transición inválida desde '{from}' mediante '{action}'")]
    InvalidTransition {
        from: &'static str,
        action: &'static str,
    },

    /// Duración fuera del rango permitido (`1..=180` minutos).
    #[error("duración inválida: {mins} minutos (debe estar entre 1 y 180)")]
    InvalidDuration { mins: u16 },

    /// El nombre de categoría no puede estar vacío.
    #[error("el nombre de la categoría no puede estar vacío")]
    EmptyCategoryName,

    /// El título de la tarea no puede estar vacío.
    #[error("el título de la tarea no puede estar vacío")]
    EmptyTaskTitle,

    /// El texto del ítem de agenda no puede estar vacío.
    #[error("el texto del ítem de agenda no puede estar vacío")]
    EmptyAgendaItemText,

    /// El título del evento de agenda no puede estar vacío.
    #[error("el título del evento de agenda no puede estar vacío")]
    EmptyAgendaEventTitle,

    /// Fecha lógica de agenda inválida (se espera `YYYY-MM-DD`).
    #[error("fecha de agenda inválida '{0}'; se espera formato YYYY-MM-DD")]
    InvalidAgendaDate(String),

    /// Rango horario inválido en evento (`ends_at_ms` debe ser posterior a `starts_at_ms`).
    #[error("rango horario inválido: el fin ({ends_at_ms}) debe ser posterior al inicio ({starts_at_ms})")]
    InvalidEventRange { starts_at_ms: i64, ends_at_ms: i64 },

    /// Rango horario inválido al reprogramar una sesión (`ended_at_ms` debe ser posterior a `started_at_ms`).
    #[error("rango horario inválido en sesión: el fin ({ended_at_ms}) debe ser posterior al inicio ({started_at_ms})")]
    InvalidSessionTimeRange {
        started_at_ms: i64,
        ended_at_ms: i64,
    },

    /// Duración de sesión fuera de los límites editables (`1..=720` minutos).
    #[error(
        "duración de sesión fuera de límites ({duration_ms} ms; permitido entre 1 y 720 minutos)"
    )]
    SessionDurationOutOfBounds { duration_ms: u64 },

    /// No se puede reprogramar o redimensionar la sesión actualmente activa.
    #[error("no se puede modificar el horario de la sesión actualmente activa")]
    CannotEditActiveSession,

    /// No se puede restaurar una copia de seguridad mientras hay una sesión en curso.
    #[error("no se puede restaurar una copia de seguridad mientras hay una sesión activa")]
    CannotRestoreBackupDuringActiveSession,

    /// Punto de corte inválido al dividir una sesión (cada mitad requiere al menos 1 minuto).
    #[error(
        "punto de corte inválido ({split_at_ms}) para la sesión [{started_at_ms}, {ended_at_ms}]"
    )]
    InvalidSplitPoint {
        split_at_ms: i64,
        started_at_ms: i64,
        ended_at_ms: i64,
    },

    /// Las dos sesiones seleccionadas no son compatibles para fusionarse.
    #[error("las sesiones seleccionadas no pueden fusionarse (deben ser distintas, del mismo tipo y no activas)")]
    IncompatibleMergeSessions,

    /// Transición de promoción inválida sobre un ítem de agenda.
    #[error("no se puede promover el ítem de agenda: {0}")]
    InvalidAgendaPromotion(String),

    /// Documento de planificación PPF v1 inválido.
    #[error("planificación PPF inválida: {0}")]
    InvalidPlanDocument(String),

    /// El nombre de la plantilla de planificación no puede estar vacío.
    #[error("el nombre de la plantilla no puede estar vacío")]
    EmptyTemplateName,

    /// Intento de deshacer una importación ya deshecha previamente.
    #[error("la importación '{0}' ya fue deshecha")]
    PlanAlreadyUndone(String),

    /// Regla de recurrencia inválida.
    #[error("regla de recurrencia inválida: {0}")]
    InvalidRecurrenceRule(String),

    /// El nombre del webhook no puede estar vacío.
    #[error("el nombre del webhook no puede estar vacío")]
    EmptyWebhookName,

    /// El patrón de la regla de bloqueo no puede estar vacío.
    #[error("el patrón de la regla de bloqueo no puede estar vacío")]
    EmptyBlockRulePattern,

    /// Patrón de regla de bloqueo inválido o protegido.
    #[error("patrón de regla de bloqueo inválido o protegido: '{0}'")]
    InvalidBlockRulePattern(String),

    /// Pack predefinido de bloqueo desconocido.
    #[error("pack de bloqueo desconocido: '{0}'")]
    UnknownBlockPack(String),

    /// URL de webhook inválida o insegura.
    #[error("URL de webhook inválida '{0}'; usa https:// (o http:// solo en red local)")]
    InvalidWebhookUrl(String),

    /// Color hexadecimal inválido (se espera `#RRGGBB`).
    #[error("color hexadecimal inválido '{0}'; se espera formato #RRGGBB")]
    InvalidHexColor(String),

    /// Puntuación de foco fuera de rango (`1..=5`).
    #[error("puntuación de foco inválida: {0} (debe estar entre 1 y 5)")]
    InvalidFocusScore(u8),

    /// Entidad solicitada no encontrada.
    #[error("{entity} con id '{id}' no encontrado")]
    NotFound { entity: &'static str, id: String },

    /// Error proveniente del puerto de persistencia.
    #[error("error de almacenamiento: {0}")]
    Storage(String),

    /// Error proveniente de un adaptador de plataforma.
    #[error("error de plataforma: {0}")]
    Platform(String),
}
