//! # `pomodorum-platform`
//!
//! Adaptadores nativos de sistema operativo para **Pomodorum**.
//! Encapsula reloj monotónico, generación de UUIDv7, capacidades por plataforma,
//! bloqueador de distracciones, DND, audio nativo, webhooks y `NoopPlatform`.

pub mod app_discovery;
pub mod audio;
pub mod blocker;
pub mod dnd;
pub mod idle;
pub mod webhooks;

use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub use app_discovery::{discover_installed_apps, is_protected_app};
pub use audio::NativeAudioEngine;
pub use blocker::OsDistractionBlocker;
pub use dnd::OsDndController;
pub use idle::OsIdleDetector;
use pomodorum_domain::{
    AgendaEventId, AgendaItemId, BlockRuleId, CalendarAccountId, CategoryId, Clock, DomainError,
    EventId, ExternalEventId, IdGenerator, PlanImportId, PlanTemplateId, PlatformAdapter,
    PlatformCapabilities, ReflectionId, SessionId, SoundCue, TaskId, WebhookId,
};
use uuid::Uuid;
pub use webhooks::HttpWebhookDispatcher;

/// Reloj de producción basado en `Instant` monotónico y `SystemTime` UTC.
#[derive(Debug)]
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_monotonic_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn now_utc_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(0)
    }
}

/// Generador de identificadores ordenables temporalmente (`UUIDv7`).
#[derive(Debug, Default)]
pub struct UuidV7Generator;

impl IdGenerator for UuidV7Generator {
    fn next_session_id(&self) -> SessionId {
        SessionId(Uuid::now_v7())
    }

    fn next_category_id(&self) -> CategoryId {
        CategoryId(Uuid::now_v7())
    }

    fn next_reflection_id(&self) -> ReflectionId {
        ReflectionId(Uuid::now_v7())
    }

    fn next_event_id(&self) -> EventId {
        EventId(Uuid::now_v7())
    }

    fn next_block_rule_id(&self) -> BlockRuleId {
        BlockRuleId(Uuid::now_v7())
    }

    fn next_calendar_account_id(&self) -> CalendarAccountId {
        CalendarAccountId(Uuid::now_v7())
    }

    fn next_external_event_id(&self) -> ExternalEventId {
        ExternalEventId(Uuid::now_v7())
    }

    fn next_task_id(&self) -> TaskId {
        TaskId(Uuid::now_v7())
    }

    fn next_webhook_id(&self) -> WebhookId {
        WebhookId(Uuid::now_v7())
    }

    fn next_agenda_item_id(&self) -> AgendaItemId {
        AgendaItemId(Uuid::now_v7())
    }

    fn next_agenda_event_id(&self) -> AgendaEventId {
        AgendaEventId(Uuid::now_v7())
    }

    fn next_plan_import_id(&self) -> PlanImportId {
        PlanImportId(Uuid::now_v7())
    }

    fn next_plan_template_id(&self) -> PlanTemplateId {
        PlanTemplateId(Uuid::now_v7())
    }
}

pub fn is_linux_appimage() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some()
}

/// Devuelve las capacidades reales reportadas para la plataforma compilada.
pub fn current_platform_capabilities() -> PlatformCapabilities {
    #[cfg(target_os = "macos")]
    {
        PlatformCapabilities {
            tray_text: true,
            floating_mini_timer: true,
            global_shortcuts: true,
            web_blocker: true,
            app_blocker: true,
            system_dnd: dnd::OsDndController::is_available(),
            native_notifications: true,
            haptics: false,
            system_calendar_read: true,
            system_calendar_write: true,
            idle_detection: idle::OsIdleDetector::is_available(),
            prefer_native_audio: false,
            url_scheme: false,
        }
    }

    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        PlatformCapabilities {
            tray_text: true,
            floating_mini_timer: true,
            global_shortcuts: !is_wayland,
            web_blocker: true,
            app_blocker: true,
            system_dnd: dnd::OsDndController::is_available(),
            native_notifications: true,
            haptics: false,
            system_calendar_read: true,
            system_calendar_write: true,
            idle_detection: idle::OsIdleDetector::is_available(),
            prefer_native_audio: is_linux_appimage(),
            url_scheme: false,
        }
    }

    #[cfg(target_os = "windows")]
    {
        PlatformCapabilities {
            tray_text: false,
            floating_mini_timer: true,
            global_shortcuts: true,
            web_blocker: true,
            app_blocker: true,
            system_dnd: dnd::OsDndController::is_available(),
            native_notifications: true,
            haptics: false,
            system_calendar_read: true,
            system_calendar_write: true,
            idle_detection: idle::OsIdleDetector::is_available(),
            prefer_native_audio: false,
            url_scheme: false,
        }
    }

    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        PlatformCapabilities {
            tray_text: false,
            floating_mini_timer: false,
            global_shortcuts: false,
            web_blocker: false,
            app_blocker: false,
            system_dnd: cfg!(target_os = "android"),
            native_notifications: true,
            haptics: true,
            system_calendar_read: false,
            system_calendar_write: false,
            idle_detection: false,
            prefer_native_audio: false,
            url_scheme: false,
        }
    }

    #[cfg(not(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "windows",
        target_os = "ios",
        target_os = "android"
    )))]
    {
        PlatformCapabilities::default()
    }
}

#[cfg(any(target_os = "linux", test))]
fn sanitize_path_list(
    value: &std::ffi::OsStr,
    appdir: &std::path::Path,
) -> Option<std::ffi::OsString> {
    let filtered: Vec<std::path::PathBuf> = std::env::split_paths(value)
        .filter(|path| !path.starts_with(appdir))
        .collect();
    if filtered.is_empty() {
        None
    } else {
        std::env::join_paths(filtered).ok()
    }
}

#[cfg(target_os = "linux")]
fn sanitize_appimage_env(cmd: &mut std::process::Command) {
    if std::env::var_os("APPIMAGE").is_none() && std::env::var_os("APPDIR").is_none() {
        return;
    }

    let appdir_os = std::env::var_os("APPDIR");
    let appdir_path = appdir_os.as_ref().map(std::path::PathBuf::from);

    if let (Some(appdir), Some(ld_library_path)) =
        (appdir_path.as_deref(), std::env::var_os("LD_LIBRARY_PATH"))
    {
        match sanitize_path_list(&ld_library_path, appdir) {
            Some(cleaned) => {
                cmd.env("LD_LIBRARY_PATH", cleaned);
            }
            None => {
                cmd.env_remove("LD_LIBRARY_PATH");
            }
        }
    } else {
        cmd.env_remove("LD_LIBRARY_PATH");
    }

    if let (Some(appdir), Some(path_val)) = (appdir_path.as_deref(), std::env::var_os("PATH")) {
        if let Some(cleaned) = sanitize_path_list(&path_val, appdir) {
            cmd.env("PATH", cleaned);
        }
    }

    const APPIMAGE_ENV_OVERRIDES: &[&str] = &[
        "LD_PRELOAD",
        "GIO_MODULE_DIR",
        "GSETTINGS_SCHEMA_DIR",
        "GST_PLUGIN_PATH",
        "GST_PLUGIN_SYSTEM_PATH",
        "GST_PLUGIN_SYSTEM_PATH_1_0",
        "GST_PLUGIN_SCANNER",
        "GTK_PATH",
        "GTK_EXE_PREFIX",
        "GDK_PIXBUF_MODULE_FILE",
        "GDK_PIXBUF_MODULEDIR",
        "QT_PLUGIN_PATH",
        "QML2_IMPORT_PATH",
    ];
    let appdir_str = appdir_os.as_ref().map(|s| s.to_string_lossy().into_owned());
    for var in APPIMAGE_ENV_OVERRIDES {
        if let Some(val) = std::env::var_os(var) {
            let should_remove = match &appdir_str {
                Some(prefix) => val.to_string_lossy().contains(prefix.as_str()),
                None => true,
            };
            if should_remove {
                cmd.env_remove(var);
            }
        }
    }
}

/// Crea un `Command` listo para invocar binarios del sistema host:
/// - En Windows suprime la ventana de consola (`CREATE_NO_WINDOW`).
/// - En Linux dentro de un AppImage limpia `LD_LIBRARY_PATH` y overrides de runtime
///   para evitar conflictos glibc/ABI con binarios del host (`paplay`, `gdbus`, `xdg-open`, etc.).
pub fn host_command(program: &str) -> std::process::Command {
    #[cfg_attr(
        not(any(target_os = "windows", target_os = "linux")),
        allow(unused_mut)
    )]
    let mut cmd = std::process::Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(target_os = "linux")]
    {
        sanitize_appimage_env(&mut cmd);
    }
    cmd
}

/// Envía una notificación nativa del sistema operativo de forma no bloqueante.
pub fn send_os_notification(title: &str, body: &str) -> Result<(), DomainError> {
    #[cfg(target_os = "linux")]
    {
        let spawned = host_command("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.Notifications",
                "--object-path",
                "/org/freedesktop/Notifications",
                "--method",
                "org.freedesktop.Notifications.Notify",
                "Pomodorum",
                "0",
                "alarm-symbolic",
                title,
                body,
                "[]",
                "{}",
                "5000",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();

        if spawned.is_err() {
            let fallback = host_command("notify-send")
                .args(["-a", "Pomodorum", title, body])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            if let Err(err) = fallback {
                tracing::debug!(?err, "sin demonio de notificaciones Linux disponible");
            }
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            esc(body),
            esc(title)
        );
        if let Err(err) = host_command("osascript")
            .args(["-e", &script])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            tracing::debug!(?err, "error enviando notificación macOS");
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let esc_xml = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&apos;")
        };
        let t_xml = esc_xml(title);
        let b_xml = esc_xml(body);
        let ps_escape = |s: &str| s.replace('\'', "''");
        let script = format!(
            "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
$xml.LoadXml('<toast><visual><binding template=\"ToastText02\"><text id=\"1\">{}</text><text id=\"2\">{}</text></binding></visual></toast>'); \
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Pomodorum').Show($toast);",
            ps_escape(&t_xml),
            ps_escape(&b_xml)
        );
        if let Err(err) = host_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            tracing::debug!(?err, "error enviando notificación Windows");
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        tracing::debug!(
            title,
            body,
            "notificación nativa no implementada en este OS"
        );
        Ok(())
    }
}

/// Adaptador seguro e idempotente para Fase 1 y pruebas sin efectos laterales en el OS.
#[derive(Debug, Default)]
pub struct NoopPlatform;

impl PlatformAdapter for NoopPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        current_platform_capabilities()
    }

    fn set_blocking(&self, enabled: bool) -> Result<(), DomainError> {
        tracing::debug!(enabled, "NoopPlatform::set_blocking");
        Ok(())
    }

    fn set_dnd(&self, enabled: bool) -> Result<(), DomainError> {
        tracing::debug!(enabled, "NoopPlatform::set_dnd");
        Ok(())
    }

    fn update_tray(&self, label: &str, active: bool) -> Result<(), DomainError> {
        tracing::debug!(label, active, "NoopPlatform::update_tray");
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), DomainError> {
        tracing::debug!(title, body, "NoopPlatform::notify");
        Ok(())
    }

    fn play_sound(&self, cue: SoundCue) -> Result<(), DomainError> {
        tracing::debug!(?cue, "NoopPlatform::play_sound");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_clock_is_monotonic() {
        let clock = SystemClock::new();
        let t1 = clock.now_monotonic_ms();
        let t2 = clock.now_monotonic_ms();
        assert!(t2 >= t1);
        assert!(clock.now_utc_ms() > 0);
    }

    #[test]
    fn noop_platform_is_idempotent() {
        let platform = NoopPlatform;
        assert!(platform.set_blocking(true).is_ok());
        assert!(platform.set_blocking(false).is_ok());
        assert!(platform.update_tray("25:00", true).is_ok());
        assert!(platform.play_sound(SoundCue::SessionStart).is_ok());
    }

    #[test]
    fn current_platform_capabilities_reports_honest_flags() {
        let caps = current_platform_capabilities();
        assert!(caps.native_notifications);
        assert!(!caps.url_scheme);
        #[cfg(target_os = "macos")]
        assert!(!caps.system_dnd);
        #[cfg(target_os = "linux")]
        assert!(caps.floating_mini_timer);
    }

    #[test]
    fn sanitize_path_list_strips_appdir_entries_and_preserves_host_paths() {
        let appdir = std::path::Path::new("/tmp/.mount_PomodoXYZ");
        let joined = std::env::join_paths([
            "/tmp/.mount_PomodoXYZ/usr/lib",
            "/tmp/.mount_PomodoXYZ/usr/lib/x86_64-linux-gnu",
            "/usr/local/lib",
        ])
        .expect("join_paths");
        let cleaned = sanitize_path_list(&joined, appdir).expect("host path should remain");
        let remaining: Vec<std::path::PathBuf> = std::env::split_paths(&cleaned).collect();
        assert_eq!(remaining, vec![std::path::PathBuf::from("/usr/local/lib")]);

        let only_appdir = std::env::join_paths(["/tmp/.mount_PomodoXYZ/usr/lib"]).expect("join");
        assert!(sanitize_path_list(&only_appdir, appdir).is_none());
    }
}
