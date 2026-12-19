//! Controlador de No Molestar (Do Not Disturb) por sistema operativo con estado de crash recovery.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use pomodorum_domain::DomainError;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn command_exists(bin: &str) -> bool {
    crate::host_command("which")
        .arg(bin)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Controlador de No Molestar del sistema operativo.
#[derive(Debug)]
pub struct OsDndController {
    state_file: Option<PathBuf>,
    enabled_by_us: Mutex<bool>,
}

impl Default for OsDndController {
    fn default() -> Self {
        Self::new(None)
    }
}

impl OsDndController {
    pub fn new(state_file: Option<PathBuf>) -> Self {
        let persisted = state_file
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|raw| raw.contains("\"dnd_enabled_by_us\":true"));
        Self {
            state_file,
            enabled_by_us: Mutex::new(persisted),
        }
    }

    pub fn is_available() -> bool {
        #[cfg(target_os = "linux")]
        {
            command_exists("gsettings")
                || command_exists("dunstctl")
                || command_exists("makoctl")
                || command_exists("kwriteconfig6")
                || command_exists("kwriteconfig5")
        }
        #[cfg(target_os = "macos")]
        {
            command_exists("defaults")
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            false
        }
    }

    fn persist_flag(&self, value: bool) {
        if let Some(path) = &self.state_file {
            if value {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(path, "{\"dnd_enabled_by_us\":true}");
            } else if path.exists() {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), DomainError> {
        if enabled {
            apply_os_dnd(true);
            if let Ok(mut guard) = self.enabled_by_us.lock() {
                *guard = true;
            }
            self.persist_flag(true);
            return Ok(());
        }

        let was_enabled_by_us = self.enabled_by_us.lock().map(|g| *g).unwrap_or(false);
        if !was_enabled_by_us {
            return Ok(());
        }

        apply_os_dnd(false);
        if let Ok(mut guard) = self.enabled_by_us.lock() {
            *guard = false;
        }
        self.persist_flag(false);
        Ok(())
    }
}

fn apply_os_dnd(enable: bool) {
    #[cfg(target_os = "linux")]
    {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_kde = desktop.contains("kde") || desktop.contains("plasma");

        if !is_kde && command_exists("gsettings") {
            let banner_val = if enable { "false" } else { "true" };
            let _ = crate::host_command("gsettings")
                .args([
                    "set",
                    "org.gnome.desktop.notifications",
                    "show-banners",
                    banner_val,
                ])
                .status();
        }
        if is_kde || command_exists("kwriteconfig6") || command_exists("kwriteconfig5") {
            let bin = if command_exists("kwriteconfig6") {
                Some("kwriteconfig6")
            } else if command_exists("kwriteconfig5") {
                Some("kwriteconfig5")
            } else {
                None
            };
            if let Some(kwrite) = bin {
                if enable {
                    let _ = crate::host_command(kwrite)
                        .args([
                            "--file",
                            "plasmanotifyrc",
                            "--group",
                            "DoNotDisturb",
                            "--key",
                            "Until",
                            "2099-01-01T00:00:00Z",
                        ])
                        .status();
                } else {
                    let _ = crate::host_command(kwrite)
                        .args([
                            "--file",
                            "plasmanotifyrc",
                            "--group",
                            "DoNotDisturb",
                            "--key",
                            "Until",
                            "--delete",
                        ])
                        .status();
                }
                let _ = crate::host_command("gdbus")
                    .args([
                        "call",
                        "--session",
                        "--dest",
                        "org.freedesktop.Notifications",
                        "--object-path",
                        "/org/freedesktop/Notifications",
                        "--method",
                        "org.kde.Notifications.ReloadConfig",
                    ])
                    .status();
            }
        }
        if command_exists("dunstctl") {
            let paused_val = if enable { "true" } else { "false" };
            let _ = crate::host_command("dunstctl")
                .args(["set-paused", paused_val])
                .status();
        }
        if command_exists("makoctl") {
            let flag = if enable { "-a" } else { "-r" };
            let _ = crate::host_command("makoctl")
                .args(["mode", flag, "do-not-disturb"])
                .status();
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = enable;
        tracing::debug!("macOS Focus/DND requiere Shortcut configurado por el usuario");
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = enable;
    }
}
