//! What an open game is doing right now, ready for the screen.

use crate::live::LiveGame;
use crate::settings::LimitSettings;

#[derive(PartialEq)]
pub struct Readings {
    /// "144 FPS   3.2 ms latency"
    pub numbers: String,
    /// The FPS of the slowest recent frames, without repeats: a steady game has just one, and the row is not redrawn.
    pub recent_fps: Vec<u32>,
}

impl Readings {
    pub fn new(settings: &LimitSettings, live: &LiveGame) -> Self {
        // From input to delivery: in Precise it is the time set aside for the frame; in the others, the game's own work.
        let latency = if settings.is_precise() { Some(settings.target_ms() * (1.0 - f64::from(settings.latency_cut) / 100.0)) } else { live.work_ms };
        let mut recent_fps: Vec<u32> = live.slowest_ms.iter().map(|ms| (1000.0 / ms).round() as u32).collect();
        recent_fps.sort_unstable();
        recent_fps.dedup();
        let latency = latency.map(|ms| format!("   {ms:.1} ms latency")).unwrap_or_default();
        Self { numbers: format!("{:.0} FPS{latency}", live.fps), recent_fps }
    }
}
