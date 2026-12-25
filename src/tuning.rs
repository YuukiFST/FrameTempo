//! Mantém a menor latência do jogo em primeiro plano, sem ação do usuário.

use crate::live::{LiveGame, SharedMemory, WorkProbe};
use crate::settings::{LimitSettings, MAXIMUM_LATENCY_CUT};
use std::collections::VecDeque;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const HISTORY_SECONDS: f64 = 300.0;
const RECENT_SECONDS: f64 = 3.0;
const FIRST_DECISION_SECONDS: f64 = 4.0;
const DECISION_SECONDS: f64 = 0.5;
const SAFETY_MS: f64 = 0.1;
/// Percentil e margem. Poucos segundos têm poucos quadros, e um pico isolado cairia no p99: percentil menor, com mais margem.
const RECENT: (f64, f64) = (0.97, 1.1);
const HISTORY: (f64, f64) = (0.99, 1.03);
const LATE_SHARE: f64 = 0.04;
const SMALLEST_USEFUL_CHANGE: i32 = 4;
const MINIMUM_RECENT: usize = 60;
const MINIMUM_HISTORY: usize = 3000;
/// Um quadro assim é um carregamento, e a troca do corte some dentro dele.
const LOADING_MS: f64 = 100.0;

/// Decide quanto da espera pode vir antes do input, a partir do trabalho real de cada quadro.
/// Aplicar uma mudança custa um quadro de uns 40 ms, porque o RTSS relê o perfil dentro do jogo. Por isso só a primeira
/// escolha e uma cena que já atrasa os quadros mudam o corte durante a partida; o resto espera um momento despercebido.
#[derive(Default)]
struct LatencyTuning {
    /// Instante e trabalho de cada quadro, em segundos e milissegundos.
    history: VecDeque<(f64, f64)>,
    recent: VecDeque<(f64, f64)>,
    first_at: Option<f64>,
    changed_at: Option<f64>,
}

impl LatencyTuning {
    fn observe(&mut self, now: f64, work_ms: f64) {
        self.first_at.get_or_insert(now);
        for (samples, seconds) in [(&mut self.history, HISTORY_SECONDS), (&mut self.recent, RECENT_SECONDS)] {
            samples.push_back((now, work_ms));
            while samples.front().is_some_and(|&(at, _)| at < now - seconds) {
                samples.pop_front();
            }
        }
    }

    /// O corte que vale a pena aplicar com o jogo em uso.
    fn decide_while_playing(&mut self, now: f64, target_ms: f64, current: i32) -> Option<i32> {
        if now - self.first_at? < FIRST_DECISION_SECONDS || self.changed_recently(now) || self.recent.len() < MINIMUM_RECENT {
            return None;
        }
        let budget_ms = target_ms * (1.0 - f64::from(current) / 100.0);
        let late = self.recent.iter().filter(|&&(_, work)| work > budget_ms).count();
        let is_late = current > 0 && late as f64 >= self.recent.len() as f64 * LATE_SHARE;
        let is_first_choice = current == 0 && self.changed_at.is_none();

        let wanted = cut_for(&self.recent, RECENT, target_ms);
        let chosen = if is_late {
            wanted.min(current - 1)
        } else if is_first_choice && wanted >= SMALLEST_USEFUL_CHANGE {
            wanted
        } else {
            return None;
        };
        self.changed_at = Some(now);
        Some(chosen)
    }

    /// O corte ideal para tudo que foi jogado, quando o jogador não veria a troca.
    fn decide_unnoticed(&mut self, now: f64, target_ms: f64, current: i32) -> Option<i32> {
        if self.history.len() < MINIMUM_HISTORY || self.changed_recently(now) {
            return None;
        }
        let wanted = cut_for(&self.history, HISTORY, target_ms);
        if (wanted - current).abs() < SMALLEST_USEFUL_CHANGE {
            return None;
        }
        self.changed_at = Some(now);
        Some(wanted)
    }

    fn changed_recently(&self, now: f64) -> bool {
        self.changed_at.is_some_and(|at| now - at < RECENT_SECONDS)
    }
}

fn cut_for(samples: &VecDeque<(f64, f64)>, (percentile, margin): (f64, f64), target_ms: f64) -> i32 {
    let mut work: Vec<f64> = samples.iter().map(|&(_, work)| work).collect();
    work.sort_by(f64::total_cmp);
    let slow_ms = work[(work.len() as f64 * percentile) as usize] * margin + SAFETY_MS;
    ((100.0 * (1.0 - slow_ms / target_ms)).floor() as i32).clamp(0, MAXIMUM_LATENCY_CUT)
}

struct Attached {
    executable: String,
    process_id: u32,
    probe: WorkProbe,
    tuning: LatencyTuning,
    next_decision: f64,
}

/// Fora de foco o jogo muda de ritmo, então a medição para, e o que ela aprendeu é gravado ali.
pub struct AutoTuner {
    clock: Instant,
    game: Option<Attached>,
}

impl AutoTuner {
    pub fn new() -> Self {
        Self { clock: Instant::now(), game: None }
    }

    pub fn is_sampling(&self) -> bool {
        self.game.is_some()
    }

    /// `settings_of` devolve os ajustes de um jogo da lista. O resultado é o jogo e o novo corte a gravar.
    pub fn tick(&mut self, memory: &SharedMemory, settings_of: impl Fn(&str) -> Option<LimitSettings>) -> Option<(String, i32)> {
        let tunable = |executable: &str| settings_of(executable).filter(LimitSettings::can_cut_latency);
        let Some(game) = &mut self.game else {
            let foreground = foreground_process_id();
            let live = memory.games().into_iter().find(|game| game.process_id == foreground)?;
            tunable(&live.executable)?;
            self.game = Some(Attached::new(&live));
            return None;
        };

        let now = self.clock.elapsed().as_secs_f64();
        let work_ms = game.probe.new_frame_ms(memory);
        if let Some(work_ms) = work_ms {
            game.tuning.observe(now, work_ms);
        }
        let is_loading = work_ms.is_some_and(|ms| ms > LOADING_MS);
        if now < game.next_decision && !is_loading {
            return None;
        }
        game.next_decision = now + DECISION_SECONDS;

        let is_playing = foreground_process_id() == game.process_id;
        let settings = tunable(&game.executable);
        let cut = settings.and_then(|s| {
            if is_playing && !is_loading {
                game.tuning.decide_while_playing(now, s.target_ms(), s.latency_cut)
            } else {
                game.tuning.decide_unnoticed(now, s.target_ms(), s.latency_cut)
            }
        });
        let chosen = cut.map(|cut| (game.executable.clone(), cut));
        if !is_playing || settings.is_none() {
            self.game = None;
        }
        chosen
    }
}

impl Attached {
    fn new(game: &LiveGame) -> Self {
        Self {
            executable: game.executable.clone(),
            process_id: game.process_id,
            probe: WorkProbe::new(game),
            tuning: LatencyTuning::default(),
            next_decision: 0.0,
        }
    }
}

fn foreground_process_id() -> u32 {
    let mut process_id = 0;
    // SAFETY: consulta a janela, sem abrir o processo do jogo.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process_id) };
    process_id
}
