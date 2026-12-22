//! Descubrimiento multiplataforma de aplicaciones instaladas y procesos activos para el App Picker visual.

use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::collections::HashSet;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::path::Path;

use pomodorum_domain::{DiscoveredApp, DomainError};

const PROTECTED_APP_NAMES: &[&str] = &[
    "pomodorum",
    "systemd",
    "init",
    "bash",
    "zsh",
    "fish",
    "sh",
    "dbus",
    "xorg",
    "wayland",
    "gnome-shell",
    "kwin",
    "explorer",
    "finder",
    "windowserver",
];

/// Normaliza un patrón de app a su nombre base en minúsculas (sin ruta ni extensión `.exe`/`.app`).
fn normalize_app_basename(pattern: &str) -> String {
    let trimmed = pattern.trim();
    let base = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    base.strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".app"))
        .unwrap_or(&base)
        .to_string()
}

/// Indica si un patrón corresponde a un proceso crítico del sistema operativo o al propio Pomodorum.
pub fn is_protected_app(pattern: &str) -> bool {
    let normalized = normalize_app_basename(pattern);
    normalized.is_empty()
        || normalized == "pomodorum"
        || normalized.starts_with("pomodorum-")
        || PROTECTED_APP_NAMES.contains(&normalized.as_str())
}

/// Extrae `(CFBundleExecutable, CFBundleIdentifier)` de un archivo `Info.plist` XML de macOS.
pub fn parse_macos_info_plist(xml: &str) -> (Option<String>, Option<String>) {
    fn extract_plist_string(xml: &str, key: &str) -> Option<String> {
        let needle = format!("<key>{key}</key>");
        let key_idx = xml.find(&needle)?;
        let after_key = &xml[key_idx + needle.len()..];
        let str_open = after_key.find("<string>")?;
        let value_start = &after_key[str_open + "<string>".len()..];
        let str_close = value_start.find("</string>")?;
        let val = value_start[..str_close].trim();
        if val.is_empty() {
            None
        } else {
            Some(val.to_string())
        }
    }

    (
        extract_plist_string(xml, "CFBundleExecutable"),
        extract_plist_string(xml, "CFBundleIdentifier"),
    )
}

/// Descubre aplicaciones instaladas y en ejecución en la plataforma actual.
pub fn discover_installed_apps() -> Result<Vec<DiscoveredApp>, DomainError> {
    #[cfg(target_os = "linux")]
    {
        Ok(discover_linux_apps())
    }
    #[cfg(target_os = "macos")]
    {
        Ok(discover_macos_apps())
    }
    #[cfg(target_os = "windows")]
    {
        Ok(discover_windows_apps())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Ok(Vec::new())
    }
}

/// Parsea una entrada `.desktop` de Linux devolviendo `(display_name, process_name, identifier)`.
pub fn parse_desktop_entry(content: &str, identifier: &str) -> Option<DiscoveredApp> {
    let mut in_desktop_entry = false;
    let mut seen_desktop_entry = false;
    let mut name: Option<String> = None;
    let mut exec_raw: Option<String> = None;
    let mut no_display = false;
    let mut hidden = false;
    let mut entry_type: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = &line[1..line.len() - 1];
            in_desktop_entry = section == "Desktop Entry";
            if in_desktop_entry {
                seen_desktop_entry = true;
            }
            continue;
        }
        if seen_desktop_entry && !in_desktop_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = Some(val.to_string()),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Name" if name.is_none() && !val.is_empty() => {
                name = Some(val.to_string());
            }
            "Exec" if exec_raw.is_none() && !val.is_empty() => {
                exec_raw = Some(val.to_string());
            }
            _ => {}
        }
    }

    if no_display || hidden {
        return None;
    }
    if let Some(ref kind) = entry_type {
        if kind != "Application" {
            return None;
        }
    }

    let display_name = name?;
    let exec_line = exec_raw?;
    let process_name = extract_exec_process_name(&exec_line)?;
    if is_protected_app(&process_name) {
        return None;
    }

    Some(DiscoveredApp {
        display_name,
        process_name,
        identifier: identifier.to_string(),
        is_running: false,
    })
}

fn tokenize_exec_line(exec_line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in exec_line.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn extract_exec_process_name(exec_line: &str) -> Option<String> {
    let tokens = tokenize_exec_line(exec_line);
    let mut iter = tokens.into_iter().peekable();

    // Saltar prefijo `env KEY=VAL ...`
    if iter.peek().is_some_and(|t| {
        let base = t.rsplit('/').next().unwrap_or(t.as_str());
        base == "env"
    }) {
        iter.next();
    }

    while let Some(tok) = iter.peek() {
        if tok.contains('=') && !tok.starts_with('/') && !tok.starts_with('-') {
            iter.next();
        } else {
            break;
        }
    }

    let first = iter.next()?;
    let base = first.rsplit('/').next().unwrap_or(&first);

    // En Flatpak (`flatpak run [opts] org.app.Id`), usar el nombre corto del App ID.
    if base == "flatpak" {
        if iter.peek().is_some_and(|t| t == "run") {
            iter.next();
            for tok in iter {
                if tok.starts_with('-') || tok.starts_with('%') {
                    continue;
                }
                let segments: Vec<&str> = tok.split('.').collect();
                let app_segment = match segments.as_slice() {
                    [.., prev, last]
                        if last.eq_ignore_ascii_case("desktop")
                            || last.eq_ignore_ascii_case("app") =>
                    {
                        *prev
                    }
                    [.., last] => *last,
                    [] => "",
                };
                let cleaned = app_segment.trim();
                if !cleaned.is_empty() {
                    return Some(cleaned.to_ascii_lowercase());
                }
            }
        }
        return None;
    }

    if base.starts_with('%') || base.is_empty() {
        return None;
    }

    Some(base.to_string())
}

#[cfg(target_os = "linux")]
pub(crate) fn running_linux_process_names() -> HashSet<String> {
    let mut running = HashSet::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return running;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(name_str) = fname.to_str() else {
            continue;
        };
        if !name_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) {
            let trimmed = comm.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                running.insert(trimmed);
            }
        }
        if let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) {
            if let Some(first_arg) = cmdline.split(|&b| b == 0).next() {
                if let Ok(arg_str) = std::str::from_utf8(first_arg) {
                    let bin = arg_str
                        .rsplit('/')
                        .next()
                        .unwrap_or(arg_str)
                        .trim()
                        .to_ascii_lowercase();
                    if !bin.is_empty() {
                        running.insert(bin);
                    }
                }
            }
        }
    }
    running
}

#[cfg(target_os = "linux")]
fn discover_linux_apps() -> Vec<DiscoveredApp> {
    let running = running_linux_process_names();
    let mut dirs = vec![
        std::path::PathBuf::from("/usr/share/applications"),
        std::path::PathBuf::from("/usr/local/share/applications"),
        std::path::PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let home_path = std::path::PathBuf::from(home);
        dirs.push(home_path.join(".local/share/applications"));
        dirs.push(home_path.join(".local/share/flatpak/exports/share/applications"));
    }

    let mut by_process: HashMap<String, DiscoveredApp> = HashMap::new();
    for dir in dirs {
        collect_desktop_files_in_dir(&dir, &running, &mut by_process);
    }

    sort_discovered_apps(by_process.into_values().collect())
}

#[cfg(target_os = "linux")]
fn collect_desktop_files_in_dir(
    dir: &Path,
    running: &HashSet<String>,
    by_process: &mut HashMap<String, DiscoveredApp>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_desktop_files_in_dir(&path, running, by_process);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let identifier = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let Some(mut app) = parse_desktop_entry(&content, identifier) else {
            continue;
        };
        let key = app.process_name.to_ascii_lowercase();
        app.is_running = running.contains(&key);
        by_process.entry(key).or_insert(app);
    }
}

#[cfg(target_os = "macos")]
fn discover_macos_apps() -> Vec<DiscoveredApp> {
    let running_output = crate::host_command("ps")
        .args(["-A", "-o", "comm="])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok();
    let running_lines: Vec<String> = running_output
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| {
                    l.trim()
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let mut dirs = vec![std::path::PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(std::path::PathBuf::from(home).join("Applications"));
    }

    let mut by_process: HashMap<String, DiscoveredApp> = HashMap::new();
    for dir in dirs {
        collect_macos_bundles(&dir, &running_lines, &mut by_process);
    }
    sort_discovered_apps(by_process.into_values().collect())
}

#[cfg(target_os = "macos")]
fn read_macos_bundle_metadata(bundle_path: &Path) -> (Option<String>, Option<String>) {
    let plist_path = bundle_path.join("Contents").join("Info.plist");
    if let Ok(xml) = std::fs::read_to_string(&plist_path) {
        let parsed = parse_macos_info_plist(&xml);
        if parsed.0.is_some() || parsed.1.is_some() {
            return parsed;
        }
    }
    // Fallback para Info.plist en formato binario (bplist00)
    if let Ok(out) = crate::host_command("plutil")
        .args(["-convert", "xml1", "-o", "-"])
        .arg(&plist_path)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    {
        if out.status.success() {
            let xml = String::from_utf8_lossy(&out.stdout);
            return parse_macos_info_plist(&xml);
        }
    }
    (None, None)
}

#[cfg(target_os = "macos")]
fn collect_macos_bundles(
    dir: &Path,
    running_names: &[String],
    by_process: &mut HashMap<String, DiscoveredApp>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("app") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let (bundle_executable, bundle_identifier) = read_macos_bundle_metadata(&path);
        let process_name = bundle_executable.unwrap_or_else(|| stem.to_string());
        if is_protected_app(&process_name) || is_protected_app(stem) {
            continue;
        }
        let proc_lower = process_name.to_ascii_lowercase();
        let stem_lower = stem.to_ascii_lowercase();
        let is_running = running_names
            .iter()
            .any(|r| r == &proc_lower || r == &stem_lower);
        let identifier = bundle_identifier.unwrap_or_else(|| path.display().to_string());
        by_process
            .entry(proc_lower)
            .or_insert_with(|| DiscoveredApp {
                display_name: stem.to_string(),
                process_name,
                identifier,
                is_running,
            });
    }
}

#[cfg(target_os = "windows")]
fn discover_windows_apps() -> Vec<DiscoveredApp> {
    #[derive(serde::Deserialize)]
    struct WinAppRow {
        display_name: String,
        process_name: String,
        identifier: String,
        is_running: bool,
    }

    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$running = @{}
Get-Process | Where-Object { $_.MainWindowTitle -and $_.ProcessName } | ForEach-Object {
    $running[$_.ProcessName.ToLower()] = $_.MainWindowTitle
}
$items = @{}
foreach ($p in $running.Keys) {
    $items[$p] = [pscustomobject]@{
        display_name = $p
        process_name = $p
        identifier = "$p.exe"
        is_running = $true
    }
}
$roots = @(
    "$env:ProgramData\Microsoft\Windows\Start Menu\Programs",
    "$env:AppData\Microsoft\Windows\Start Menu\Programs"
)
$shell = New-Object -ComObject WScript.Shell
foreach ($root in $roots) {
    if (Test-Path $root) {
        Get-ChildItem -Path $root -Filter '*.lnk' -Recurse | ForEach-Object {
            try {
                $sc = $shell.CreateShortcut($_.FullName)
                if ($sc.TargetPath -and $sc.TargetPath.ToLower().EndsWith('.exe')) {
                    $proc = [System.IO.Path]::GetFileNameWithoutExtension($sc.TargetPath)
                    $key = $proc.ToLower()
                    if ($proc -and -not $items.ContainsKey($key)) {
                        $items[$key] = [pscustomobject]@{
                            display_name = $_.BaseName
                            process_name = $proc
                            identifier = $sc.TargetPath
                            is_running = $running.ContainsKey($key)
                        }
                    } elseif ($proc -and $items.ContainsKey($key)) {
                        $items[$key].display_name = $_.BaseName
                        $items[$key].identifier = $sc.TargetPath
                    }
                }
            } catch {}
        }
    }
}
$items.Values | ConvertTo-Json -Compress
"#;

    let Ok(out) = crate::host_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let rows: Vec<WinAppRow> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else if trimmed.starts_with('{') {
        serde_json::from_str::<WinAppRow>(trimmed)
            .map(|r| vec![r])
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut by_process: HashMap<String, DiscoveredApp> = HashMap::new();
    for row in rows {
        if is_protected_app(&row.process_name) {
            continue;
        }
        let key = row.process_name.to_ascii_lowercase();
        by_process.entry(key).or_insert(DiscoveredApp {
            display_name: row.display_name,
            process_name: row.process_name,
            identifier: row.identifier,
            is_running: row.is_running,
        });
    }

    sort_discovered_apps(by_process.into_values().collect())
}

#[allow(dead_code)]
fn sort_discovered_apps(mut apps: Vec<DiscoveredApp>) -> Vec<DiscoveredApp> {
    apps.sort_by_key(|a| (!a.is_running, a.display_name.to_ascii_lowercase()));
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_flatpak_desktop_entries() {
        let slack = r#"
[Desktop Entry]
Type=Application
Name=Slack
Exec=/usr/bin/slack %U
Icon=slack
"#;
        let parsed = parse_desktop_entry(slack, "slack.desktop").unwrap();
        assert_eq!(parsed.display_name, "Slack");
        assert_eq!(parsed.process_name, "slack");
        assert_eq!(parsed.identifier, "slack.desktop");

        let env_exec = r#"
[Desktop Entry]
Type=Application
Name=Discord
Exec=env XDG_SESSION_TYPE=x11 "/opt/Discord/Discord" --start-minimized
"#;
        let parsed_env = parse_desktop_entry(env_exec, "discord.desktop").unwrap();
        assert_eq!(parsed_env.process_name, "Discord");

        let flatpak = r#"
[Desktop Entry]
Type=Application
Name=Telegram Desktop
Exec=/usr/bin/flatpak run --branch=stable --arch=x86_64 org.telegram.desktop -- %u
"#;
        let parsed_fp = parse_desktop_entry(flatpak, "org.telegram.desktop.desktop").unwrap();
        assert_eq!(parsed_fp.display_name, "Telegram Desktop");
        assert_eq!(parsed_fp.process_name, "telegram");
    }

    #[test]
    fn skips_hidden_nodisplay_and_protected_entries() {
        let hidden = "[Desktop Entry]\nType=Application\nName=Helper\nExec=/usr/bin/helper\nNoDisplay=true\n";
        assert!(parse_desktop_entry(hidden, "helper.desktop").is_none());

        let protected =
            "[Desktop Entry]\nType=Application\nName=Pomodorum\nExec=/usr/bin/pomodorum\n";
        assert!(parse_desktop_entry(protected, "pomodorum.desktop").is_none());
        assert!(is_protected_app("systemd"));
        assert!(is_protected_app("pomodorum"));
        assert!(is_protected_app("pomodorum-client"));
        assert!(is_protected_app("/bin/sh"));
        assert!(is_protected_app("Finder.app"));
        assert!(is_protected_app("WindowServer"));
        assert!(is_protected_app("explorer.exe"));
        // Aplicaciones normales cuyo nombre contiene subcadenas como "sh" NO deben quedar protegidas
        assert!(!is_protected_app("Photoshop"));
        assert!(!is_protected_app("Adobe Photoshop 2026"));
        assert!(!is_protected_app("Dashlane"));
        assert!(!is_protected_app("Google Sheets"));
        assert!(!is_protected_app("Slack"));
    }

    #[test]
    fn parses_macos_info_plist_executable_and_bundle_id() {
        let plist = r#"
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>CFBundleDisplayName</key>
    <string>Visual Studio Code</string>
    <key>CFBundleExecutable</key>
    <string>Electron</string>
    <key>CFBundleIdentifier</key>
    <string>com.microsoft.VSCode</string>
</dict>
</plist>
"#;
        let (exec_name, bundle_id) = parse_macos_info_plist(plist);
        assert_eq!(exec_name.as_deref(), Some("Electron"));
        assert_eq!(bundle_id.as_deref(), Some("com.microsoft.VSCode"));

        assert_eq!(
            parse_macos_info_plist("<plist><dict></dict></plist>"),
            (None, None)
        );
    }
}
