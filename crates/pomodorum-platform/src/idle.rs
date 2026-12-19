//! Detección nativa de tiempo de inactividad del usuario con degradación elegante.

/// Detector de inactividad de entrada del sistema operativo.
#[derive(Debug, Default)]
pub struct OsIdleDetector;

impl OsIdleDetector {
    /// Indica si la plataforma actual expone lectura de inactividad del usuario.
    pub fn is_available() -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            Self::idle_duration_ms().is_some()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            false
        }
    }

    /// Devuelve el tiempo de inactividad actual en milisegundos, o `None` si no está disponible.
    pub fn idle_duration_ms() -> Option<u64> {
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = crate::host_command("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.gnome.Mutter.IdleMonitor",
                    "--object-path",
                    "/org/gnome/Mutter/IdleMonitor/Core",
                    "--method",
                    "org.gnome.Mutter.IdleMonitor.GetIdletime",
                ])
                .output()
            {
                if out.status.success() {
                    if let Some(ms) = parse_gdbus_idletime_ms(&String::from_utf8_lossy(&out.stdout))
                    {
                        return Some(ms);
                    }
                }
            }
            if let Ok(out) = crate::host_command("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.freedesktop.ScreenSaver",
                    "--object-path",
                    "/org/freedesktop/ScreenSaver",
                    "--method",
                    "org.freedesktop.ScreenSaver.GetSessionIdleTime",
                ])
                .output()
            {
                if out.status.success() {
                    if let Some(secs) =
                        parse_gdbus_idletime_ms(&String::from_utf8_lossy(&out.stdout))
                    {
                        return Some(secs.saturating_mul(1_000));
                    }
                }
            }
            if let Ok(out) = crate::host_command("xprintidle").output() {
                if out.status.success() {
                    if let Some(ms) = parse_xprintidle_ms(&String::from_utf8_lossy(&out.stdout)) {
                        return Some(ms);
                    }
                }
            }
            None
        }

        #[cfg(target_os = "macos")]
        {
            let out = crate::host_command("ioreg")
                .args(["-c", "IOHIDSystem"])
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            parse_ioreg_hid_idle_ms(&String::from_utf8_lossy(&out.stdout))
        }

        #[cfg(target_os = "windows")]
        {
            win_idle::idle_duration_ms()
        }

        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            None
        }
    }
}

#[cfg(target_os = "windows")]
mod win_idle {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }

    pub fn idle_duration_ms() -> Option<u64> {
        let mut info = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        // SAFETY: `info` es una estructura válida en pila con `cb_size` inicializado.
        let ok = unsafe { GetLastInputInfo(&mut info) };
        if ok == 0 {
            return None;
        }
        // SAFETY: `GetTickCount` no tiene precondiciones y devuelve ms monotónicos de 32 bits.
        let now = unsafe { GetTickCount() };
        Some(u64::from(now.wrapping_sub(info.dw_time)))
    }
}

/// Parsea la salida numérica `(uint64 12345,)` o `(uint32 123,)` devuelta por `gdbus`.
pub fn parse_gdbus_idletime_ms(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("(uint64 ")
        .or_else(|| trimmed.strip_prefix("(uint32 "))?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u64>().ok()
    }
}

/// Parsea una salida numérica directa en milisegundos (`xprintidle`, etc.).
pub fn parse_xprintidle_ms(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

/// Parsea `HIDIdleTime = <nanoseconds>` de `ioreg -c IOHIDSystem`.
pub fn parse_ioreg_hid_idle_ms(raw: &str) -> Option<u64> {
    for line in raw.lines() {
        if let Some(idx) = line.find("HIDIdleTime") {
            let after = &line[idx..];
            if let Some((_, val_part)) = after.split_once('=') {
                let digits: String = val_part
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(ns) = digits.parse::<u64>() {
                    return Some(ns / 1_000_000);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_platform_idle_outputs() {
        assert_eq!(parse_gdbus_idletime_ms("(uint64 312450,)\n"), Some(312_450));
        assert_eq!(parse_gdbus_idletime_ms("(uint32 95,)\n"), Some(95));
        assert_eq!(parse_gdbus_idletime_ms("error"), None);
        assert_eq!(parse_xprintidle_ms("  45000 \n"), Some(45_000));
        assert_eq!(
            parse_ioreg_hid_idle_ms("    | |   \"HIDIdleTime\" = 12500000000\n"),
            Some(12_500)
        );
    }
}
