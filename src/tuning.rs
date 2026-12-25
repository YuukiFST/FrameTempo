//! Reduz a latência do jogo em primeiro plano, sem ação do usuário e sem arriscar o ritmo dele.

use crate::live::{SharedMemory, WorkProbe};
use crate::settings::{LimitSettings, MAXIMUM_LATENCY_CUT};
use std::collections::HashSet;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Tempo de jogo medido antes de escolher: poucos segundos podem ser só o menu, bem mais leve que a partida.
const LEARNING_SECONDS: f64 = 30.0;
const MINIMUM_SAMPLES: usize = 600;
const DECISION_SECONDS: f64 = 0.5;
/// O trabalho dos quadros mais pesados, com margem para a cena piorar.
const PERCENTILE: f64 = 0.99;
const MARGIN: f64 = 1.1;
const SAFETY_MS: f64 = 0.1;
const SMALLEST_USEFUL_CUT: i32 = 4;
/// Um jogo que já atrasa isto não tem folga para ceder.
const STEADY_LATE_SHARE: f64 = 0.02;
const HARMFUL_LATE_SHARE: f64 = 0.04;
/// Depois de uma troca, os quadros da memória do RTSS ainda são os de antes dela.
const SETTLING_SECONDS: f64 = 5.0;
const JUDGED_SECONDS: f64 = 3.0;

struct Attached {
    executable: String,
    process_id: u32,
    probe: WorkProbe,
    work_ms: Vec<f64>,
    since: f64,
    next_decision: f64,
}

/// Decide quanto da espera pode vir antes do input. Cada troca faz o RTSS reler o perfil dentro do jogo, o que custa um
/// quadro de uns 40 ms, então um jogo aberto recebe no máximo duas: uma escolha e, se os quadros atrasarem, a volta a zero.
pub struct AutoTuner {
    clock: Instant,
    game: Option<Attached>,
    /// Os processos que já tiveram a sua única escolha, mesmo que tenha sido não mexer.
    decided: HashSet<u32>,
}

impl AutoTuner {
    pub fn new() -> Self {
        Self { clock: Instant::now(), game: None, decided: HashSet::new() }
    }

    /// Só o aprendizado precisa de leituras frequentes.
    pub fn is_sampling(&self) -> bool {
        self.game.as_ref().is_some_and(|game| !self.decided.contains(&game.process_id))
    }

    /// `settings_of` devolve os ajustes de um jogo da lista. O resultado é o jogo e o novo corte a gravar.
    pub fn tick(&mut self, memory: &SharedMemory, settings_of: impl Fn(&str) -> Option<LimitSettings>) -> Option<(String, i32)> {
        let now = self.clock.elapsed().as_secs_f64();
        let tunable = |executable: &str| settings_of(executable).filter(LimitSettings::can_cut_latency);
        let Some(game) = &mut self.game else {
            let foreground = foreground_process_id();
            let live = memory.games().into_iter().find(|game| game.process_id == foreground)?;
            if tunable(&live.executable)?.latency_cut > 0 {
                self.decided.insert(live.process_id);
            }
            let probe = WorkProbe::new(&live);
            self.game = Some(Attached { executable: live.executable, process_id: live.process_id, probe, work_ms: Vec::new(), since: now, next_decision: now });
            return None;
        };

        if !self.decided.contains(&game.process_id) {
            game.work_ms.extend(game.probe.new_frame_ms(memory));
        }
        if now < game.next_decision {
            return None;
        }
        game.next_decision = now + DECISION_SECONDS;

        // Fora de foco o jogo muda de ritmo, e a medição dele não vale.
        let settings = tunable(&game.executable).filter(|_| foreground_process_id() == game.process_id);
        let Some(settings) = settings else {
            self.game = None;
            return None;
        };
        let seconds = now - game.since;
        let late_share = game.probe.late_share(memory, settings.target_ms(), JUDGED_SECONDS)?;
        let cut = if settings.latency_cut > 0 {
            (seconds >= SETTLING_SECONDS && late_share >= HARMFUL_LATE_SHARE).then_some(0)?
        } else {
            let has_learned = seconds >= LEARNING_SECONDS && game.work_ms.len() >= MINIMUM_SAMPLES;
            if !has_learned || !self.decided.insert(game.process_id) || late_share >= STEADY_LATE_SHARE {
                return None;
            }
            Some(cut_for(&mut game.work_ms, settings.target_ms())).filter(|&cut| cut >= SMALLEST_USEFUL_CUT)?
        };
        game.work_ms = Vec::new();
        game.since = now;
        Some((game.executable.clone(), cut))
    }
}

fn cut_for(work_ms: &mut [f64], target_ms: f64) -> i32 {
    work_ms.sort_by(f64::total_cmp);
    let slow_ms = work_ms[(work_ms.len() as f64 * PERCENTILE) as usize] * MARGIN + SAFETY_MS;
    ((100.0 * (1.0 - slow_ms / target_ms)).floor() as i32).clamp(0, MAXIMUM_LATENCY_CUT)
}

fn foreground_process_id() -> u32 {
    let mut process_id = 0;
    // SAFETY: consulta a janela, sem abrir o processo do jogo.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process_id) };
    process_id
}
