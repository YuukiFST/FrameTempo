//! Os números do jogo selecionado agora, prontos para a tela.

use crate::app::Game;
use crate::live::LiveGame;
use crate::view::MISSING;

#[derive(Default, PartialEq)]
pub struct Readings {
    pub is_live: bool,
    /// De onde vêm os números: do próprio jogo ou, em "All games", do que estiver aberto.
    pub source: String,
    pub live_fps: Option<f64>,
    pub fps: String,
    pub frame_time: String,
    pub latency: String,
}

impl Readings {
    pub fn new(game: &Game, live: Option<LiveGame>) -> Self {
        let Some(live) = live else { return Self::default() };
        let settings = &game.settings;
        // Do input até a entrega: no Precise é o tempo reservado ao quadro; nos outros, o próprio trabalho do jogo.
        let latency = if settings.can_cut_latency() { Some(settings.target_ms() * (1.0 - f64::from(settings.latency_cut) / 100.0)) } else { live.work_ms };
        Self {
            is_live: true,
            source: if game.is_global() { format!("Now, {}", live.executable) } else { "Now".to_owned() },
            live_fps: Some(live.fps.round()),
            fps: format!("{:.0}", live.fps),
            frame_time: if live.fps > 0.0 { format!("{:.1}", 1000.0 / live.fps) } else { MISSING.to_owned() },
            latency: latency.map_or_else(|| MISSING.to_owned(), |ms| format!("{ms:.1}")),
        }
    }
}
