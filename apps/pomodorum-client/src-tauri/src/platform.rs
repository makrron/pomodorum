use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

use pomodorum_domain::{
    BackgroundSound, BlockRule, BlockerStatus, CategoryId, DiscoveredApp, DomainError,
    PlatformAdapter, PlatformCapabilities, SoundCue, ThemeMode, UiLanguage,
};
use pomodorum_platform::{NativeAudioEngine, OsDistractionBlocker, OsDndController};
use tauri::menu::MenuItem;
use tauri::tray::TrayIcon;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub struct TrayHandles {
    pub tray: TrayIcon,
    pub status: MenuItem<tauri::Wry>,
    pub toggle_main: MenuItem<tauri::Wry>,
    pub toggle_mini: MenuItem<tauri::Wry>,
    pub toggle_timer: MenuItem<tauri::Wry>,
    pub finish_skip: MenuItem<tauri::Wry>,
    pub quit: MenuItem<tauri::Wry>,
}

/// Adaptador nativo de escritorio sobre Tauri v2 (Tray, Mini-Timer, Bloqueo, DND, Audio y Notificaciones).
pub struct TauriPlatformAdapter {
    handles: Mutex<Option<TrayHandles>>,
    lang: Mutex<UiLanguage>,
    last_tray_state: Mutex<(String, bool)>,
    blocker: OsDistractionBlocker,
    dnd: OsDndController,
    audio: NativeAudioEngine,
    sound_volume: AtomicU8,
}

impl Default for TauriPlatformAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl TauriPlatformAdapter {
    pub fn new() -> Self {
        Self::new_with_data_dir(std::env::temp_dir().join("pomodorum"))
    }

    pub fn new_with_data_dir(data_dir: PathBuf) -> Self {
        Self {
            handles: Mutex::new(None),
            lang: Mutex::new(UiLanguage::Es),
            last_tray_state: Mutex::new(("Pomodorum".to_string(), false)),
            blocker: OsDistractionBlocker::new(),
            dnd: OsDndController::new(Some(data_dir.join("platform_state.json"))),
            audio: NativeAudioEngine::new(),
            sound_volume: AtomicU8::new(70),
        }
    }

    pub fn attach_tray(&self, handles: TrayHandles) {
        if let Ok(mut guard) = self.handles.lock() {
            *guard = Some(handles);
        }
        let lang = self.lang.lock().map(|g| *g).unwrap_or(UiLanguage::Es);
        self.apply_language_to_handles(lang);
    }

    pub fn set_language(&self, lang: UiLanguage) {
        if let Ok(mut guard) = self.lang.lock() {
            *guard = lang;
        }
        self.apply_language_to_handles(lang);
    }

    fn apply_language_to_handles(&self, lang: UiLanguage) {
        let (label, active) = self
            .last_tray_state
            .lock()
            .map(|g| (g.0.clone(), g.1))
            .unwrap_or_else(|_| ("Pomodorum".to_string(), false));

        if let Ok(guard) = self.handles.lock() {
            if let Some(h) = guard.as_ref() {
                match lang {
                    UiLanguage::Es => {
                        let _ = h.toggle_main.set_text("Mostrar / Ocultar Pomodorum");
                        let _ = h.toggle_mini.set_text("Mini-Timer flotante");
                        let _ = h.toggle_timer.set_text("Iniciar / Pausar / Reanudar");
                        let _ = h.finish_skip.set_text("Completar / Saltar fase");
                        let _ = h.quit.set_text("Salir de Pomodorum");
                        let _ = h.status.set_text(if active {
                            format!("⏱ {label}")
                        } else {
                            "En reposo".to_string()
                        });
                        let _ = h.tray.set_tooltip(Some(if active {
                            format!("Pomodorum — {label}")
                        } else {
                            "Pomodorum — En reposo".to_string()
                        }));
                    }
                    UiLanguage::En => {
                        let _ = h.toggle_main.set_text("Show / Hide Pomodorum");
                        let _ = h.toggle_mini.set_text("Floating Mini-Timer");
                        let _ = h.toggle_timer.set_text("Start / Pause / Resume");
                        let _ = h.finish_skip.set_text("Complete / Skip phase");
                        let _ = h.quit.set_text("Quit Pomodorum");
                        let _ = h.status.set_text(if active {
                            format!("⏱ {label}")
                        } else {
                            "Idle".to_string()
                        });
                        let _ = h.tray.set_tooltip(Some(if active {
                            format!("Pomodorum — {label}")
                        } else {
                            "Pomodorum — Idle".to_string()
                        }));
                    }
                }
            }
        }
    }
}

impl PlatformAdapter for TauriPlatformAdapter {
    fn capabilities(&self) -> PlatformCapabilities {
        pomodorum_platform::current_platform_capabilities()
    }

    fn set_blocking(&self, enabled: bool) -> Result<(), DomainError> {
        self.blocker.set_enabled(enabled)
    }

    fn set_dnd(&self, enabled: bool) -> Result<(), DomainError> {
        self.dnd.set_enabled(enabled)
    }

    fn sync_block_rules(&self, rules: &[BlockRule]) -> Result<(), DomainError> {
        self.blocker.sync_rules(rules);
        Ok(())
    }

    fn set_blocker_context(&self, category_id: Option<CategoryId>) {
        self.blocker.set_context(category_id);
    }

    fn enforce_active_app_blocks(&self) -> Result<Vec<String>, DomainError> {
        self.blocker.enforce_active_app_blocks()
    }

    fn discover_installed_apps(&self) -> Result<Vec<DiscoveredApp>, DomainError> {
        pomodorum_platform::discover_installed_apps()
    }

    fn set_native_audio(
        &self,
        enabled: bool,
        volume: u8,
        background: BackgroundSound,
        focusing: bool,
    ) -> Result<(), DomainError> {
        self.sound_volume.store(volume.min(100), Ordering::Relaxed);
        self.audio
            .set_background(background, volume, enabled && focusing)
    }

    fn blocker_status(&self) -> BlockerStatus {
        self.blocker.status(
            OsDndController::is_available(),
            NativeAudioEngine::is_available(),
        )
    }

    fn update_tray(&self, label: &str, active: bool) -> Result<(), DomainError> {
        if let Ok(mut guard) = self.last_tray_state.lock() {
            *guard = (label.to_string(), active);
        }
        let lang = self.lang.lock().map(|g| *g).unwrap_or(UiLanguage::Es);

        let idle_word = match lang {
            UiLanguage::Es => "En reposo",
            UiLanguage::En => "Idle",
        };
        let tooltip = if active {
            format!("Pomodorum — {label}")
        } else {
            format!("Pomodorum — {idle_word}")
        };
        let status_text = if active {
            format!("⏱ {label}")
        } else {
            idle_word.to_string()
        };

        if let Ok(guard) = self.handles.lock() {
            if let Some(h) = guard.as_ref() {
                let _ = h.tray.set_tooltip(Some(tooltip));
                let _ = h.tray.set_title(Some(if active { label } else { "" }));
                let _ = h.status.set_text(status_text);
            }
        }
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), DomainError> {
        pomodorum_platform::send_os_notification(title, body)
    }

    fn play_sound(&self, cue: SoundCue) -> Result<(), DomainError> {
        let volume = self.sound_volume.load(Ordering::Relaxed);
        self.audio.play_cue(cue, volume)
    }

    fn idle_duration_ms(&self) -> Option<u64> {
        pomodorum_platform::OsIdleDetector::idle_duration_ms()
    }
}

/// Sincroniza el tema nativo de barra de título en las ventanas Tauri (macOS/Windows/Linux).
pub fn apply_window_theme(app: &AppHandle, mode: ThemeMode) {
    let target = match mode {
        ThemeMode::Dark => Some(tauri::Theme::Dark),
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::System => None,
    };
    for label in ["main", "mini"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.set_theme(target);
        }
    }
}

/// Muestra y enfoca la ventana principal de Pomodorum.
pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// Alterna la visibilidad de la ventana flotante Mini-Timer (`mini`), creándola la primera vez.
pub fn toggle_mini_timer_window(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("mini") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            win.hide().map_err(|e| e.to_string())?;
            return Ok(false);
        }
        let _ = win.unminimize();
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        return Ok(true);
    }

    WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html".into()))
        .title("Pomodorum Mini")
        .inner_size(276.0, 86.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .background_color(tauri::window::Color(35, 33, 33, 255))
        .build()
        .map_err(|e| e.to_string())?;

    Ok(true)
}
