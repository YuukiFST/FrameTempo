//! What an open game is doing right now, ready for the screen.

use crate::engine::EngineStats;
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
        // Without the driver's report, Precise still knows the time it sets aside for each frame.
        let reserved = settings.is_precise().then(|| settings.target_ms() * (1.0 - f64::from(settings.latency_cut) / 100.0));
        let latency = live.frame.map(|frame| frame.latency_ms).or(reserved);
        Self::from_parts(live.fps, latency, &live.slowest_ms)
    }

    /// `None` until the engine has seen a second of play.
    pub fn from_engine(stats: &EngineStats) -> Option<Self> {
        /// As many as RTSS sums up in each group.
        const BLOCK: usize = 16;
        let total: f64 = stats.intervals_ms.iter().sum();
        if total < 1000.0 && stats.intervals_ms.len() < BLOCK {
            return None;
        }
        // Whole groups counted from the newest frame, so the oldest one is not a leftover.
        let slowest_ms: Vec<f64> = stats.intervals_ms.rchunks_exact(BLOCK).map(|block| block.iter().copied().fold(0.0, f64::max)).collect();
        let latency = (stats.latency_ms > 0.0).then_some(stats.latency_ms);
        Some(Self::from_parts(1000.0 * stats.intervals_ms.len() as f64 / total, latency, &slowest_ms))
    }

    fn from_parts(fps: f64, latency: Option<f64>, slowest_ms: &[f64]) -> Self {
        let mut recent_fps: Vec<u32> = slowest_ms.iter().map(|ms| (1000.0 / ms).round() as u32).collect();
        recent_fps.sort_unstable();
        recent_fps.dedup();
        let latency = latency.map(|ms| format!("   {ms:.1} ms latency")).unwrap_or_default();
        Self { numbers: format!("{fps:.0} FPS{latency}"), recent_fps }
    }
}
