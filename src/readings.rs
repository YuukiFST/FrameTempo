//! Os números do jogo selecionado, calculados dos últimos quadros que o RTSS registrou.

use crate::app::Game;
use crate::live::LiveGame;
use crate::view::MISSING;

const LATE_MS: f64 = 0.5;
const WORK_SMOOTHING: f64 = 0.2;

/// O que a tela mostra do jogo selecionado agora.
#[derive(Default)]
pub struct Readings {
    pub is_live: bool,
    pub state: String,
    pub fps: String,
    pub low: String,
    pub latency: String,
    pub late: String,
    pub work_ms: Option<f64>,
    pub frametimes_ms: Vec<f64>,
}

impl Readings {
    pub fn new(game: &Game, live: Option<LiveGame>, previous_work_ms: Option<f64>) -> Self {
        let Some(live) = live else {
            let state = if game.is_global() { "Applies to every game that is not on the list" } else { &game.name };
            return Self { state: state.to_owned(), ..Self::default() };
        };
        let missing = || MISSING.to_owned();
        let settings = &game.settings;
        // Do input até a entrega: no Precise é o tempo reservado ao quadro; nos outros, o próprio trabalho do jogo.
        let latency = if settings.can_cut_latency() { Some(settings.target_ms() * (1.0 - f64::from(settings.latency_cut) / 100.0)) } else { live.work_ms };
        Self {
            is_live: true,
            state: if game.is_global() { format!("Applies to {}, running now", live.executable) } else { format!("{}, running now", live.executable) },
            fps: format!("{:.0}", live.fps),
            low: one_percent_low(&live.frametimes_ms).map_or_else(missing, |fps| format!("{fps:.0}")),
            latency: latency.map_or_else(missing, |ms| format!("{ms:.1} ms")),
            late: late_share(&live.frametimes_ms, settings.target_ms()).map_or_else(missing, |share| format!("{:.1}%", share * 100.0)),
            work_ms: live.work_ms.map(|now| previous_work_ms.map_or(now, |before| before + (now - before) * WORK_SMOOTHING)),
            frametimes_ms: live.frametimes_ms,
        }
    }
}

fn one_percent_low(frametimes_ms: &[f64]) -> Option<f64> {
    let count = frametimes_ms.len() / 100;
    if count == 0 {
        return None;
    }
    let mut slowest = frametimes_ms.to_vec();
    slowest.sort_by(|a, b| b.total_cmp(a));
    Some(1000.0 * count as f64 / slowest[..count].iter().sum::<f64>())
}

fn late_share(frametimes_ms: &[f64], target_ms: f64) -> Option<f64> {
    if target_ms <= 0.0 || frametimes_ms.is_empty() {
        return None;
    }
    let late = frametimes_ms.iter().filter(|&&ms| ms > target_ms + LATE_MS).count();
    Some(late as f64 / frametimes_ms.len() as f64)
}
