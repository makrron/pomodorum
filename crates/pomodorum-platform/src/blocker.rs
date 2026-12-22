//! Bloqueador de distracciones por sistema operativo (watcher de apps) con limpieza segura de hosts heredado.

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::Stdio;
use std::sync::Mutex;

pub use pomodorum_domain::normalize_domain;
use pomodorum_domain::{
    filter_rules_for_category, parse_website_rule, BlockRule, BlockRuleType, BlockerStatus,
    CategoryId, DomainError,
};

use crate::app_discovery::is_protected_app;

const START_MARKER: &str = "# >>> POMODORUM BLOCKER START >>>";
const END_MARKER: &str = "# <<< POMODORUM BLOCKER END <<<";

/// Comprueba si un archivo `hosts` contiene un bloque gestionado por Pomodorum.
pub fn has_pomodorum_block(content: &str) -> bool {
    content.contains(START_MARKER) && content.contains(END_MARKER)
}

/// Elimina cualquier bloque previo de Pomodorum preservando el resto del archivo `hosts`.
pub fn remove_hosts_block(original: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in original.lines() {
        let trimmed = line.trim();
        if trimmed == START_MARKER {
            skipping = true;
            continue;
        }
        if trimmed == END_MARKER {
            skipping = false;
            continue;
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut joined = out.join("\n");
    if !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn default_hosts_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(root) = std::env::var("SystemRoot") {
            return PathBuf::from(root).join("System32/drivers/etc/hosts");
        }
        PathBuf::from("C:\\Windows\\System32\\drivers\\etc\\hosts")
    }
    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("/etc/hosts")
    }
}

#[cfg(target_os = "linux")]
fn is_linux_app_running(app_name: &str) -> bool {
    let target = app_name.trim().to_ascii_lowercase();
    if target.is_empty() {
        return false;
    }
    crate::app_discovery::running_linux_process_names().contains(&target)
}

/// Detecta si un patrón corresponde a un Bundle Identifier de macOS (ej. `com.tinyspeck.slackmacgap`).
pub fn is_macos_bundle_id(pattern: &str) -> bool {
    let trimmed = pattern.trim();
    if trimmed.is_empty()
        || trimmed.contains(' ')
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    parts.len() >= 3 && parts.iter().all(|p| !p.is_empty())
}

fn enforce_app_rule(pattern: &str) -> bool {
    if is_protected_app(pattern) {
        return false;
    }
    let app_name = pattern.trim();

    #[cfg(target_os = "linux")]
    {
        if !is_linux_app_running(app_name) {
            return false;
        }
        let killed_exact = crate::host_command("pkill")
            .args(["-TERM", "-i", "-x", app_name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if killed_exact {
            return true;
        }
        // En Linux, `/proc/<pid>/comm` trunca el nombre a 15 caracteres.
        let truncated: String = app_name.chars().take(15).collect();
        if truncated.len() < app_name.len() && !truncated.is_empty() {
            return crate::host_command("pkill")
                .args(["-TERM", "-i", "-x", &truncated])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        }
        false
    }

    #[cfg(target_os = "macos")]
    {
        let esc = app_name.replace('\\', "\\\\").replace('"', "\\\"");
        if is_macos_bundle_id(app_name) {
            let check_script = format!("application id \"{esc}\" is running");
            let is_running = crate::host_command("osascript")
                .args(["-e", &check_script])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .is_ok_and(|o| {
                    o.status.success()
                        && String::from_utf8_lossy(&o.stdout)
                            .trim()
                            .eq_ignore_ascii_case("true")
                });
            if !is_running {
                return false;
            }
            let quit_script = format!("tell application id \"{esc}\" to quit");
            return crate::host_command("osascript")
                .args(["-e", &quit_script])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        }

        let running = crate::host_command("pgrep")
            .args(["-ix", app_name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !running {
            return false;
        }
        let script = format!("tell application \"{esc}\" to quit");
        let quit_ok = crate::host_command("osascript")
            .args(["-e", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if quit_ok {
            return true;
        }
        crate::host_command("pkill")
            .args(["-TERM", "-i", "-x", app_name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(target_os = "windows")]
    {
        let exe = if app_name.to_ascii_lowercase().ends_with(".exe") {
            app_name.to_string()
        } else {
            format!("{app_name}.exe")
        };
        crate::host_command("taskkill")
            .args(["/IM", &exe])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = app_name;
        false
    }
}

/// Bloqueador real de webs y apps por sistema operativo.
#[derive(Debug)]
pub struct OsDistractionBlocker {
    hosts_path: PathBuf,
    rules: Mutex<Vec<BlockRule>>,
    active: Mutex<bool>,
    active_category_id: Mutex<Option<CategoryId>>,
    last_error: Mutex<Option<String>>,
}

impl Default for OsDistractionBlocker {
    fn default() -> Self {
        Self::new()
    }
}

impl OsDistractionBlocker {
    pub fn new() -> Self {
        Self::with_hosts_path(default_hosts_path())
    }

    pub fn with_hosts_path(hosts_path: PathBuf) -> Self {
        Self {
            hosts_path,
            rules: Mutex::new(Vec::new()),
            active: Mutex::new(false),
            active_category_id: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    pub fn hosts_path(&self) -> &Path {
        &self.hosts_path
    }

    pub fn sync_rules(&self, rules: &[BlockRule]) {
        if let Ok(mut guard) = self.rules.lock() {
            *guard = rules.to_vec();
        }
    }

    pub fn set_context(&self, category_id: Option<CategoryId>) {
        if let Ok(mut guard) = self.active_category_id.lock() {
            *guard = category_id;
        }
    }

    fn is_hosts_writable(&self) -> bool {
        fs::OpenOptions::new()
            .write(true)
            .open(&self.hosts_path)
            .is_ok()
    }

    fn set_last_error(&self, msg: Option<String>) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = msg;
        }
    }

    fn clear_hosts_if_present(&self) {
        self.set_last_error(None);
        let Ok(current) = fs::read_to_string(&self.hosts_path) else {
            return;
        };
        if !has_pomodorum_block(&current) {
            return;
        }
        let cleaned = remove_hosts_block(&current);
        let _ = fs::write(&self.hosts_path, cleaned);
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), DomainError> {
        if !enabled {
            if let Ok(mut active) = self.active.lock() {
                *active = false;
            }
            self.clear_hosts_if_present();
            return Ok(());
        }

        // El bloqueo web corre íntegramente en la extensión WebExtension MV3; no se modifica /etc/hosts.
        self.set_last_error(None);
        if let Ok(mut active) = self.active.lock() {
            *active = true;
        }
        Ok(())
    }

    pub fn enforce_active_app_blocks(&self) -> Result<Vec<String>, DomainError> {
        let is_active = self.active.lock().map(|g| *g).unwrap_or(false);
        if !is_active {
            return Ok(Vec::new());
        }
        let rules = self.rules.lock().map(|g| g.clone()).unwrap_or_default();
        let active_category_id = self.active_category_id.lock().map(|g| *g).unwrap_or(None);

        let mut closed_apps = Vec::new();
        for rule in filter_rules_for_category(&rules, active_category_id) {
            if rule.rule_type == BlockRuleType::App {
                let trimmed = rule.pattern.trim();
                if !trimmed.is_empty()
                    && !closed_apps
                        .iter()
                        .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
                    && enforce_app_rule(trimmed)
                {
                    closed_apps.push(trimmed.to_string());
                }
            }
        }
        Ok(closed_apps)
    }

    pub fn status(&self, dnd_available: bool, native_audio_available: bool) -> BlockerStatus {
        let rules = self.rules.lock().map(|g| g.clone()).unwrap_or_default();
        let active = self.active.lock().map(|g| *g).unwrap_or(false);
        let active_category_id = self.active_category_id.lock().map(|g| *g).unwrap_or(None);
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());

        let counted_rules: Vec<&BlockRule> = if active {
            filter_rules_for_category(&rules, active_category_id)
        } else {
            rules
                .iter()
                .filter(|r| r.enabled && r.deleted_at_ms.is_none())
                .collect()
        };

        let blocked_websites_count = u32::try_from(
            counted_rules
                .iter()
                .filter(|r| {
                    r.rule_type == BlockRuleType::Website
                        && parse_website_rule(&r.pattern).is_some()
                })
                .count(),
        )
        .unwrap_or(0);
        let blocked_apps_count = u32::try_from(
            counted_rules
                .iter()
                .filter(|r| r.rule_type == BlockRuleType::App && !r.pattern.trim().is_empty())
                .count(),
        )
        .unwrap_or(0);

        BlockerStatus {
            active,
            hosts_writable: self.is_hosts_writable(),
            dnd_available,
            native_audio_available,
            blocked_websites_count,
            blocked_apps_count,
            last_error,
            active_category_id,
            watcher_active: active && blocked_apps_count > 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use pomodorum_domain::BlockRuleId;
    use tempfile::tempdir;
    use uuid::Uuid;

    use super::*;

    fn mk_rule(
        rule_type: BlockRuleType,
        pattern: &str,
        category_id: Option<CategoryId>,
    ) -> BlockRule {
        BlockRule {
            id: BlockRuleId(Uuid::now_v7()),
            rule_type,
            pattern: pattern.into(),
            enabled: true,
            category_id,
            created_at_ms: 0,
            updated_at_ms: 0,
            deleted_at_ms: None,
        }
    }

    #[test]
    fn never_writes_hosts_when_enabled_and_cleans_legacy_block_on_disable() {
        let dir = tempdir().unwrap();
        let hosts_path = dir.path().join("hosts");
        let legacy_hosts =
            format!("127.0.0.1 localhost\n{START_MARKER}\n127.0.0.1 x.com\n{END_MARKER}\n");
        fs::write(&hosts_path, &legacy_hosts).unwrap();

        let blocker = OsDistractionBlocker::with_hosts_path(hosts_path.clone());
        blocker.sync_rules(&[
            mk_rule(BlockRuleType::Website, "x.com", None),
            mk_rule(BlockRuleType::Website, "youtube.com", None),
        ]);

        // Activar el bloqueador no modifica el archivo hosts
        blocker.set_enabled(true).unwrap();
        assert_eq!(fs::read_to_string(&hosts_path).unwrap(), legacy_hosts);
        assert!(blocker.status(true, true).last_error.is_none());

        // Desactivar limpia silenciosamente cualquier bloque heredado
        blocker.set_enabled(false).unwrap();
        let content_off = fs::read_to_string(&hosts_path).unwrap();
        assert!(!has_pomodorum_block(&content_off));
        assert_eq!(content_off, "127.0.0.1 localhost\n");
    }

    #[test]
    fn filters_rules_by_active_category_without_touching_hosts() {
        let dir = tempdir().unwrap();
        let hosts_path = dir.path().join("hosts");
        fs::write(&hosts_path, "127.0.0.1 localhost\n").unwrap();

        let cat_writing = CategoryId(Uuid::now_v7());
        let cat_coding = CategoryId(Uuid::now_v7());
        let blocker = OsDistractionBlocker::with_hosts_path(hosts_path.clone());
        blocker.sync_rules(&[
            mk_rule(BlockRuleType::Website, "reddit.com", Some(cat_writing)),
            mk_rule(BlockRuleType::App, "discord", Some(cat_coding)),
        ]);

        blocker.set_context(Some(cat_writing));
        blocker.set_enabled(true).unwrap();
        assert_eq!(
            fs::read_to_string(&hosts_path).unwrap(),
            "127.0.0.1 localhost\n"
        );
        let st_writing = blocker.status(true, true);
        assert!(st_writing.active);
        assert_eq!(st_writing.active_category_id, Some(cat_writing));
        assert_eq!(st_writing.blocked_websites_count, 1);
        assert_eq!(st_writing.blocked_apps_count, 0);
        assert!(!st_writing.watcher_active);

        blocker.set_context(Some(cat_coding));
        blocker.set_enabled(true).unwrap();
        let st_coding = blocker.status(true, true);
        assert_eq!(st_coding.blocked_websites_count, 0);
        assert_eq!(st_coding.blocked_apps_count, 1);
        assert!(st_coding.watcher_active);
    }

    #[test]
    fn counts_path_and_allow_website_rules_without_hosts_writes() {
        let dir = tempdir().unwrap();
        let hosts_path = dir.path().join("hosts");
        fs::write(&hosts_path, "127.0.0.1 localhost\n").unwrap();

        let blocker = OsDistractionBlocker::with_hosts_path(hosts_path.clone());
        blocker.sync_rules(&[
            mk_rule(BlockRuleType::Website, "x.com", None),
            mk_rule(BlockRuleType::Website, "youtube.com/shorts", None),
            mk_rule(BlockRuleType::Website, "!x.com/messages", None),
            mk_rule(BlockRuleType::Website, "!reddit.com", None),
        ]);

        blocker.set_enabled(true).unwrap();
        assert_eq!(
            fs::read_to_string(&hosts_path).unwrap(),
            "127.0.0.1 localhost\n"
        );

        let st = blocker.status(true, true);
        assert_eq!(st.blocked_websites_count, 4);
    }

    #[test]
    fn recognizes_macos_bundle_ids_vs_process_names() {
        assert!(is_macos_bundle_id("com.tinyspeck.slackmacgap"));
        assert!(is_macos_bundle_id("org.mozilla.firefox"));
        assert!(!is_macos_bundle_id("Slack"));
        assert!(!is_macos_bundle_id("Google Chrome"));
        assert!(!is_macos_bundle_id("discord.exe"));
        assert!(!is_macos_bundle_id("/Applications/Slack.app"));
    }
}
