//! Máquina de estados finita (FSM) pura del temporizador Pomodoro y efectos como datos.

mod effects;
mod remote;
mod state;
mod transition;

#[cfg(test)]
mod tests;

pub use effects::{format_mm_ss, TimerEffect};
pub use state::{
    RemoteLivePhase, RemoteLiveSnapshot, SoundCue, TimerContext, TimerInput, TimerState,
};
pub use transition::transition;
