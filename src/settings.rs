//! A game's limit and the memory of the last FPS chosen.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Values in the order of the RTSS "Framerate limiter mode" selector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LimiterMode {
    Async = 0,
    FrontEdgeSync = 1,
    BackEdgeSync = 2,
    Reflex = 3,
}

impl LimiterMode {
    pub fn from_rtss(value: u32) -> Self {
        match value {
            1 => Self::FrontEdgeSync,
            2 => Self::BackEdgeSync,
            3 => Self::Reflex,
            _ => Self::Async,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LimitSettings {
    /// 0 means no limit.
    pub fps: f64,
    pub mode: LimiterMode,
    /// Percentage of the frame waited before the game reads input, instead of after. Only applies to `FrontEdgeSync`.
    pub latency_cut: i32,
    /// Precise lent to Reflex while the graphics card cannot keep up, so frames do not pile up in front of it.
    pub is_relieving_gpu: bool,
}

pub const MAXIMUM_LATENCY_CUT: i32 = 90;

impl LimitSettings {
    pub fn target_ms(&self) -> f64 {
        if self.fps > 0.0 { 1000.0 / self.fps } else { 0.0 }
    }

    pub fn is_precise(&self) -> bool {
        self.fps > 0.0 && self.mode == LimiterMode::FrontEdgeSync
    }

    pub fn rtss_mode(&self) -> LimiterMode {
        if self.is_relieving_gpu && self.is_precise() { LimiterMode::Reflex } else { self.mode }
    }

    /// Changes the limit while keeping the time the game has to build the frame.
    pub fn with_fps(self, fps: f64) -> Self {
        if self.fps <= 0.0 || fps <= 0.0 || self.latency_cut == 0 {
            return Self { fps, ..self };
        }
        let cut = (100.0 - f64::from(100 - self.latency_cut) * fps / self.fps).floor() as i32;
        Self { fps, latency_cut: cut.clamp(0, MAXIMUM_LATENCY_CUT), ..self }
    }
}

/// Keeps each game's last FPS, because turning the limit off in RTSS means writing 0 and the number is lost.
pub struct RememberedLimits {
    path: PathBuf,
    limits: BTreeMap<String, f64>,
}

impl RememberedLimits {
    pub fn load() -> Self {
        let path = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("FrameTempo").join("limits.txt");
        let limits = fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.rsplit_once('='))
            .filter_map(|(game, fps)| Some((game.to_lowercase(), fps.parse().ok()?)))
            .collect();
        Self { path, limits }
    }

    pub fn find(&self, game: &str) -> Option<f64> {
        self.limits.get(&game.to_lowercase()).copied()
    }

    /// Losing this memory only sends the field back to the default, so a failed write does not interrupt the user.
    pub fn remember(&mut self, game: &str, fps: f64) {
        if self.limits.insert(game.to_lowercase(), fps) == Some(fps) {
            return;
        }
        let text: String = self.limits.iter().map(|(game, fps)| format!("{game}={fps}\n")).collect();
        if let Some(directory) = self.path.parent() {
            let _ = fs::create_dir_all(directory);
        }
        let _ = fs::write(&self.path, text);
    }
}
