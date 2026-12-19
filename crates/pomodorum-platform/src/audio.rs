//! Motor de audio nativo en Rust puro (síntesis PCM WAV + reproducción OS sin deps C/ALSA).

use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use pomodorum_domain::{BackgroundSound, DomainError, SoundCue};

const SAMPLE_RATE: u32 = 44_100;

fn encode_wav_i16(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = u32::try_from(samples.len() * 2).unwrap_or(u32::MAX);
    let riff_len = 36_u32.saturating_add(data_len);
    let byte_rate = sample_rate * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1_u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16_u16.to_le_bytes()); // Bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// Sintetiza una señal WAV para un aviso de transición (`SoundCue`).
pub fn synthesize_cue_wav(cue: SoundCue, volume: u8) -> Vec<u8> {
    let gain = f32::from(volume.min(100)) / 100.0;
    let (freqs, dur_secs): (&[f32], f32) = match cue {
        SoundCue::SessionStart => (&[528.0, 660.0], 0.55),
        SoundCue::SessionComplete => (&[587.33, 880.0], 0.55),
        SoundCue::BreakComplete => (&[440.0, 554.37], 0.55),
        SoundCue::DistractionBlocked => (&[523.25, 349.23], 0.45),
    };
    let total_samples = (SAMPLE_RATE as f32 * dur_secs) as usize;
    let mut samples = Vec::with_capacity(total_samples);

    for i in 0..total_samples {
        let t = i as f32 / SAMPLE_RATE as f32;
        let env = (-t * 6.5).exp() * (t * 40.0).min(1.0);
        let mut val = 0.0_f32;
        for (idx, &freq) in freqs.iter().enumerate() {
            let delay = idx as f32 * 0.08;
            if t >= delay {
                let local_t = t - delay;
                val += (TAU * freq * local_t).sin() * (-local_t * 6.0).exp();
            }
        }
        let scaled = (val * env * gain * 0.35 * f32::from(i16::MAX))
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        samples.push(scaled);
    }

    encode_wav_i16(&samples, SAMPLE_RATE)
}

/// Sintetiza un clip WAV loopable de 4 segundos para sonido ambiental de fondo.
pub fn synthesize_background_wav(sound: BackgroundSound, volume: u8) -> Vec<u8> {
    let gain = f32::from(volume.min(100)) / 100.0;
    let total_samples = (SAMPLE_RATE * 4) as usize;
    let mut samples = Vec::with_capacity(total_samples);

    match sound {
        BackgroundSound::None => return Vec::new(),
        BackgroundSound::Ticking => {
            for i in 0..total_samples {
                let in_sec = i % SAMPLE_RATE as usize;
                let t = in_sec as f32 / SAMPLE_RATE as f32;
                let val = if t < 0.035 {
                    (TAU * 1200.0 * t).sin() * (-t * 140.0).exp() * 0.45
                } else {
                    0.0
                };
                let scaled = (val * gain * f32::from(i16::MAX))
                    .clamp(f32::from(i16::MIN), f32::from(i16::MAX))
                    as i16;
                samples.push(scaled);
            }
        }
        BackgroundSound::BrownNoise | BackgroundSound::Rain => {
            let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
            let mut brown = 0.0_f32;
            let decay = if sound == BackgroundSound::Rain {
                0.92_f32
            } else {
                0.985_f32
            };
            let amp = if sound == BackgroundSound::Rain {
                0.28_f32
            } else {
                0.22_f32
            };
            for _ in 0..total_samples {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                let white = ((rng as i32) as f32) / (i32::MAX as f32);
                brown = (brown * decay + white * (1.0 - decay)).clamp(-1.0, 1.0);
                let scaled = (brown * amp * gain * f32::from(i16::MAX))
                    .clamp(f32::from(i16::MIN), f32::from(i16::MAX))
                    as i16;
                samples.push(scaled);
            }
        }
    }

    encode_wav_i16(&samples, SAMPLE_RATE)
}

fn find_player_bin() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        for bin in ["paplay", "pw-play", "aplay"] {
            if crate::host_command("which")
                .arg(bin)
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return Some(bin);
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        Some("afplay")
    }
    #[cfg(target_os = "windows")]
    {
        Some("powershell")
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

fn spawn_wav_playback(bin: &str, path: &Path) -> std::io::Result<Child> {
    #[cfg(target_os = "windows")]
    {
        let escaped = path.display().to_string().replace('\'', "''");
        let script = format!("(New-Object Media.SoundPlayer '{escaped}').PlaySync()");
        crate::host_command(bin)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
    #[cfg(not(target_os = "windows"))]
    {
        crate::host_command(bin)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
}

fn spawn_wav_loop_playback(bin: &str, path: &Path) -> std::io::Result<Child> {
    #[cfg(target_os = "windows")]
    {
        let escaped = path.display().to_string().replace('\'', "''");
        let script = format!(
            "(New-Object Media.SoundPlayer '{escaped}').PlayLooping(); while ($true) {{ Start-Sleep -Seconds 3600 }}"
        );
        crate::host_command(bin)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
    #[cfg(not(target_os = "windows"))]
    {
        spawn_wav_playback(bin, path)
    }
}

#[derive(Default)]
struct BgLoopState {
    active_key: Option<(BackgroundSound, u8)>,
    stop_flag: Option<Arc<Mutex<bool>>>,
    current_child: Option<Arc<Mutex<Option<Child>>>>,
}

/// Motor nativo de audio para avisos y sonido ambiental en bucle.
pub struct NativeAudioEngine {
    temp_dir: PathBuf,
    bg_state: Mutex<BgLoopState>,
}

impl std::fmt::Debug for NativeAudioEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeAudioEngine")
            .field("temp_dir", &self.temp_dir)
            .finish()
    }
}

impl Default for NativeAudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeAudioEngine {
    pub fn new() -> Self {
        let temp_dir = std::env::temp_dir().join("pomodorum-audio");
        let _ = fs::create_dir_all(&temp_dir);
        Self {
            temp_dir,
            bg_state: Mutex::new(BgLoopState::default()),
        }
    }

    pub fn is_available() -> bool {
        find_player_bin().is_some()
    }

    pub fn play_cue(&self, cue: SoundCue, volume: u8) -> Result<(), DomainError> {
        let Some(bin) = find_player_bin() else {
            return Ok(());
        };
        let wav = synthesize_cue_wav(cue, volume);
        let name = match cue {
            SoundCue::SessionStart => "cue_start.wav",
            SoundCue::SessionComplete => "cue_complete.wav",
            SoundCue::BreakComplete => "cue_break.wav",
            SoundCue::DistractionBlocked => "cue_blocked.wav",
        };
        let path = self.temp_dir.join(name);
        if fs::write(&path, wav).is_ok() {
            if let Ok(mut child) = spawn_wav_playback(bin, &path) {
                thread::spawn(move || match child.wait() {
                    Ok(status) if !status.success() => {
                        tracing::warn!(
                            bin,
                            ?status,
                            "native audio player exited with non-zero status"
                        );
                    }
                    Err(err) => {
                        tracing::warn!(bin, ?err, "failed waiting for native audio player");
                    }
                    Ok(_) => {}
                });
            }
        }
        Ok(())
    }

    pub fn set_background(
        &self,
        sound: BackgroundSound,
        volume: u8,
        active: bool,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .bg_state
            .lock()
            .map_err(|_| DomainError::Platform("audio mutex envenenado".to_string()))?;

        if !active || sound == BackgroundSound::None {
            if let Some(flag) = guard.stop_flag.take() {
                if let Ok(mut f) = flag.lock() {
                    *f = true;
                }
            }
            if let Some(child_arc) = guard.current_child.take() {
                if let Ok(mut ch) = child_arc.lock() {
                    if let Some(mut child) = ch.take() {
                        let _ = child.kill();
                    }
                }
            }
            guard.active_key = None;
            return Ok(());
        }

        if guard.active_key == Some((sound, volume)) {
            return Ok(());
        }

        // Detener bucle anterior si cambió el sonido o volumen
        if let Some(flag) = guard.stop_flag.take() {
            if let Ok(mut f) = flag.lock() {
                *f = true;
            }
        }
        if let Some(child_arc) = guard.current_child.take() {
            if let Ok(mut ch) = child_arc.lock() {
                if let Some(mut child) = ch.take() {
                    let _ = child.kill();
                }
            }
        }

        let Some(bin) = find_player_bin() else {
            return Ok(());
        };

        let wav = synthesize_background_wav(sound, volume);
        let path = self.temp_dir.join("bg_loop.wav");
        if fs::write(&path, wav).is_err() {
            return Ok(());
        }

        let stop_flag = Arc::new(Mutex::new(false));
        let child_arc: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        guard.active_key = Some((sound, volume));
        guard.stop_flag = Some(stop_flag.clone());
        guard.current_child = Some(child_arc.clone());

        thread::spawn(move || loop {
            if stop_flag.lock().map(|f| *f).unwrap_or(true) {
                break;
            }
            match spawn_wav_loop_playback(bin, &path) {
                Ok(child) => {
                    if let Ok(mut ch) = child_arc.lock() {
                        *ch = Some(child);
                    }
                    loop {
                        if stop_flag.lock().map(|f| *f).unwrap_or(true) {
                            if let Ok(mut ch) = child_arc.lock() {
                                if let Some(mut c) = ch.take() {
                                    let _ = c.kill();
                                }
                            }
                            return;
                        }
                        let finished = child_arc
                            .lock()
                            .ok()
                            .and_then(|mut ch| {
                                ch.as_mut().and_then(|c| c.try_wait().ok().flatten())
                            })
                            .is_some();
                        if finished {
                            break;
                        }
                        thread::sleep(Duration::from_millis(120));
                    }
                }
                Err(_) => break,
            }
        });

        Ok(())
    }
}

impl Drop for NativeAudioEngine {
    fn drop(&mut self) {
        let _ = self.set_background(BackgroundSound::None, 0, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_valid_riff_wave_headers() {
        let cue = synthesize_cue_wav(SoundCue::SessionStart, 80);
        assert!(cue.len() > 44);
        assert_eq!(&cue[0..4], b"RIFF");
        assert_eq!(&cue[8..12], b"WAVE");

        let blocked_cue = synthesize_cue_wav(SoundCue::DistractionBlocked, 80);
        assert!(blocked_cue.len() > 44);
        assert_eq!(&blocked_cue[0..4], b"RIFF");
        assert_eq!(&blocked_cue[8..12], b"WAVE");

        let bg = synthesize_background_wav(BackgroundSound::Rain, 50);
        assert!(bg.len() > 44);
        assert_eq!(&bg[0..4], b"RIFF");

        assert!(synthesize_background_wav(BackgroundSound::None, 50).is_empty());
    }
}
