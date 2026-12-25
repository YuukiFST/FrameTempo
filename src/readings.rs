//! O que um jogo aberto está fazendo agora, pronto para a tela.

use crate::live::LiveGame;
use crate::settings::LimitSettings;

#[derive(PartialEq)]
pub struct Readings {
    /// "144 FPS   3.2 ms latency"
    pub numbers: String,
    /// Os FPS dos quadros mais lentos de há pouco, sem repetição: num jogo estável é um só, e a linha não se redesenha.
    pub recent_fps: Vec<u32>,
}

impl Readings {
    pub fn new(settings: &LimitSettings, live: &LiveGame) -> Self {
        // Do input até a entrega: no Precise é o tempo reservado ao quadro; nos outros, o próprio trabalho do jogo.
        let latency = if settings.is_precise() { Some(settings.target_ms() * (1.0 - f64::from(settings.latency_cut) / 100.0)) } else { live.work_ms };
        let mut recent_fps: Vec<u32> = live.slowest_ms.iter().map(|ms| (1000.0 / ms).round() as u32).collect();
        recent_fps.sort_unstable();
        recent_fps.dedup();
        let latency = latency.map(|ms| format!("   {ms:.1} ms latency")).unwrap_or_default();
        Self { numbers: format!("{:.0} FPS{latency}", live.fps), recent_fps }
    }
}
