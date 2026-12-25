//! O limite de um jogo e a memória do último FPS escolhido.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Valores na ordem do seletor "Framerate limiter mode" do RTSS.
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
    /// 0 significa sem limite.
    pub fps: f64,
    pub mode: LimiterMode,
    /// Porcentagem do quadro esperada antes de o jogo ler o input, em vez de depois. Só vale em `FrontEdgeSync`.
    pub latency_cut: i32,
}

pub const MAXIMUM_LATENCY_CUT: i32 = 90;
/// Acima disto o quadro já é tão curto que o corte quase não reduz a latência, e qualquer variação do jogo vira atraso:
/// a 310 FPS, um corte alto derruba uma carga variável para 262.
const FASTEST_TUNED_FPS: f64 = 200.0;

impl LimitSettings {
    pub fn target_ms(&self) -> f64 {
        if self.fps > 0.0 { 1000.0 / self.fps } else { 0.0 }
    }

    pub fn is_precise(&self) -> bool {
        self.fps > 0.0 && self.mode == LimiterMode::FrontEdgeSync
    }

    pub fn can_cut_latency(&self) -> bool {
        self.is_precise() && self.fps <= FASTEST_TUNED_FPS
    }

    /// Troca o limite mantendo o tempo que o jogo tem para montar o quadro.
    pub fn with_fps(self, fps: f64) -> Self {
        if fps > FASTEST_TUNED_FPS {
            return Self { fps, latency_cut: 0, ..self };
        }
        if self.fps <= 0.0 || fps <= 0.0 || self.latency_cut == 0 {
            return Self { fps, ..self };
        }
        let cut = (100.0 - f64::from(100 - self.latency_cut) * fps / self.fps).floor() as i32;
        Self { fps, latency_cut: cut.clamp(0, MAXIMUM_LATENCY_CUT), ..self }
    }
}

/// Guarda o último FPS de cada jogo, porque no RTSS desligar o limite é gravar 0 e o número se perde.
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

    /// Perder esta lembrança só faz o campo voltar ao padrão, então uma falha ao gravar não interrompe o usuário.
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
