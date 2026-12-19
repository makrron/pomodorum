//! # `pomodorum-domain`
//!
//! Núcleo puro de dominio de **Pomodorum**.
//!
//! Este crate no realiza operaciones de I/O, no accede al reloj del sistema directamente
//! y no depende de frameworks de UI, base de datos ni red. Toda la lógica del ciclo
//! Pomodoro (máquina de estados finita, efectos como datos, entidades y puertos)
//! vive aquí para garantizar determinismo y portabilidad total.

pub mod blocker;
pub mod error;
pub mod events;
pub mod model;
pub mod ports;
pub mod ppf;
pub mod timer;

pub use blocker::{
    default_block_packs, evaluate_url_against_specs, expand_website_domains,
    expand_website_rule_specs, filter_rules_for_category, find_block_pack, normalize_domain,
    parse_website_rule, BlockPack, DiscoveredApp, ExtensionBlockerState, ExtensionBridgeStatus,
    ExtensionSyncSummary, ExtensionTodaySummary, WebMatchResult, WebsiteRuleSpec,
};
pub use error::DomainError;
pub use events::{DomainEvent, SessionEventRecord};
pub use model::{
    compute_time_budget, days_to_iso_date, duplicate_session, iso_date_to_days,
    iso_weekday_from_days, merge_sessions, next_recurrence_date, reschedule_session,
    shift_iso_date, split_session, validate_agenda_date, validate_duration_mins,
    validate_hex_color, validate_recurrence_rule, validate_webhook_url, AgendaEvent, AgendaEventId,
    AgendaItem, AgendaItemId, AgendaItemKind, AgendaTriageStatus, AnalyticsReport, BackgroundSound,
    BackupInfo, BackupRestoreReport, BlockRule, BlockRuleId, BlockRuleType, BlockerStatus,
    BreakKind, CalendarAccount, CalendarAccountId, CalendarExportStatus, CalendarProviderKind,
    CalendarSubcalendar, CalendarSyncSummary, Category, CategoryBreakdown, CategoryId, DayBucket,
    EventId, EventReminderDelivery, EventReminderFocusPolicy, EventReminderSource,
    ExternalCalendarEvent, ExternalEventId, FocusRating, IdleDetectedEvent, IdleResolution,
    ImportConflictPolicy, IntentionSuggestion, Mood, PlanImportBatch, PlanImportId,
    PlanImportRecord, PlanImportSummary, PlanTemplate, PlanTemplateId, PlatformCapabilities,
    Preferences, RecurrenceRule, Reflection, ReflectionId, Session, SessionCalendarExport,
    SessionHistoryItem, SessionId, SessionKind, SessionStatus, SessionTimePatch,
    SystemCalendarInfo, Task, TaskId, TaskPriority, TaskStatus, TaskTimeStats, TaskWithStats,
    ThemeMode, TimeBudgetSummary, TodaySummary, UiLanguage, UpcomingEventReminder,
    WebhookDeliveryResult, WebhookEndpoint, WebhookEventKind, WebhookFormat, WebhookId,
    WebhookPayload, MAX_SESSION_EDIT_DURATION_MS, MIN_SESSION_EDIT_DURATION_MS,
};
pub use ports::{
    AgendaRepository, AnalyticsReader, BackupStore, BlockRuleRepository, BoxFuture,
    CalendarConnector, CalendarRepository, CategoryRepository, Clock, IdGenerator,
    PlanImportRepository, PlatformAdapter, PreferencesRepository, PullCalendarResult, SecretStore,
    SessionRepository, TaskRepository, WebhookDispatcher, WebhookRepository,
};
pub use ppf::{
    parse_and_validate_ppf_v1, ppf_v1_ai_prompt_template, ppf_v1_json_schema,
    strip_markdown_json_fence, validate_hhmm, PpfCategory, PpfDayBudgetPreview, PpfDocument,
    PpfEvent, PpfEventTarget, PpfIssueSeverity, PpfItemAction, PpfMeta, PpfPreview,
    PpfPreviewCategory, PpfPreviewEvent, PpfPreviewTask, PpfRecurrence, PpfRelativeDue,
    PpfRelativeEventTime, PpfTask, PpfTaskDestination, PpfValidationIssue, PPF_V1_SCHEMA,
};
pub use timer::{
    format_mm_ss, transition, RemoteLivePhase, RemoteLiveSnapshot, SoundCue, TimerContext,
    TimerEffect, TimerInput, TimerState,
};
