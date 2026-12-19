//! Adaptador de plataforma para el modo web self-hosted.

use pomodorum_domain::{DomainError, PlatformAdapter, PlatformCapabilities, SoundCue};

/// Adaptador web que degrada de forma segura las capacidades exclusivas del SO.
#[derive(Debug, Default)]
pub struct WebPlatformAdapter;

impl PlatformAdapter for WebPlatformAdapter {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities::default()
    }

    fn set_blocking(&self, enabled: bool) -> Result<(), DomainError> {
        tracing::debug!(enabled, "WebPlatformAdapter::set_blocking (noop)");
        Ok(())
    }

    fn set_dnd(&self, enabled: bool) -> Result<(), DomainError> {
        tracing::debug!(enabled, "WebPlatformAdapter::set_dnd (noop)");
        Ok(())
    }

    fn update_tray(&self, label: &str, active: bool) -> Result<(), DomainError> {
        tracing::debug!(label, active, "WebPlatformAdapter::update_tray (noop)");
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), DomainError> {
        tracing::debug!(title, body, "WebPlatformAdapter::notify (noop)");
        Ok(())
    }

    fn play_sound(&self, cue: SoundCue) -> Result<(), DomainError> {
        tracing::debug!(?cue, "WebPlatformAdapter::play_sound (noop)");
        Ok(())
    }
}
