//! Reduz a latência do jogo em primeiro plano, sem ação do usuário e sem arriscar o ritmo dele.

use crate::live::{SharedMemory, WorkProbe};
use crate::settings::{LimitSettings, MAXIMUM_LATENCY_CUT};
use std::collections::HashMap;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Tempo de jogo medido antes de escolher: poucos segundos podem ser só o menu, bem mais leve que a partida.
const LEARNING_SECONDS: f64 = 30.0;
/// Num jogo muito lento as amostras demoram, e procurá-las para sempre gastaria CPU dele.
const GIVE_UP_SECONDS: f64 = 2.0 * LEARNING_SECONDS;
const MINIMUM_SAMPLES: usize = 600;
const DECISION_SECONDS: f64 = 0.5;
/// O trabalho dos quadros mais pesados, com margem para a cena piorar. Com 0.99, um jogo com um pico em cada 200 quadros
/// passava a atrasar um quadro por segundo; assim ele fica tão pontual quanto sem corte.
const PERCENTILE: f64 = 0.998;
const MARGIN: f64 = 1.05;
const SAFETY_MS: f64 = 0.1;
const SMALLEST_USEFUL_CUT: i32 = 4;
/// Um jogo que já atrasa isto não tem folga para ceder.
const STEADY_LATE_SHARE: f64 = 0.02;
const HARMFUL_LATE_SHARE: f64 = 0.04;
const LATE_RATIO: f64 = 1.15;
/// Depois de uma troca, os quadros da memória do RTSS ainda são os de antes dela.
const SETTLING_SECONDS: f64 = 5.0;
const JUDGED_SECONDS: f64 = 3.0;
/// A segunda cobre o caso comum de a primeira ter medido só o menu.
const MAXIMUM_CHOICES: u32 = 2;

/// Fora das placas NVIDIA o RTSS não informa o trabalho do jogo, então os cortes são experimentados do menor ao maior,
/// até um atrasar quadros.
const TRIAL_CUTS: [i32; 5] = [30, 50, 62, 72, 80];
const TRIAL_SECONDS: f64 = SETTLING_SECONDS + 8.0;
/// Mais exigente que o normal: aqui qualquer atraso já é resposta.
const TRIAL_LATE_RATIO: f64 = 1.05;
const TRIAL_LATE_SHARE: f64 = 0.003;
/// Com tanto atraso, a experiência nem precisa terminar.
const FAILED_LATE_SHARE: f64 = 0.02;

#[derive(Clone, Copy)]
struct Trial {
    step: usize,
    /// Se o usuário muda o limite no meio, o que já se aprendeu não vale mais.
    fps: f64,
}

impl Trial {
    /// O maior corte que não atrasou nada.
    fn proven_cut(self) -> i32 {
        self.step.checked_sub(1).map_or(0, |step| TRIAL_CUTS[step])
    }
}

struct Attached {
    executable: String,
    process_id: u32,
    probe: WorkProbe,
    work_ms: Vec<f64>,
    trial: Option<Trial>,
    /// Há quanto tempo o jogo está em primeiro plano desde a última troca. Sair dele pausa, sem perder o que já se mediu.
    focused_seconds: f64,
    has_focus: bool,
    last_tick: f64,
    next_decision: f64,
}

/// Decide quanto da espera pode vir antes do input. Cada troca faz o RTSS reler o perfil dentro do jogo, o que custa um
/// quadro de uns 48 ms, então um jogo aberto recebe no máximo `MAXIMUM_CHOICES` escolhas, cada uma com uma volta a zero se os
/// quadros atrasarem, ou uma única série de `TRIAL_CUTS`. O corte fica no perfil, e na próxima vez já vale desde o começo.
pub struct AutoTuner {
    clock: Instant,
    game: Option<Attached>,
    /// Quantas escolhas cada processo já teve, contando as de não mexer.
    choices: HashMap<u32, u32>,
    /// O jogo atual ainda está sendo medido para uma escolha.
    is_learning: bool,
}

impl AutoTuner {
    pub fn new() -> Self {
        Self { clock: Instant::now(), game: None, choices: HashMap::new(), is_learning: false }
    }

    /// Só o aprendizado precisa de leituras frequentes.
    pub fn is_sampling(&self) -> bool {
        self.is_learning && self.game.as_ref().is_some_and(|game| game.has_focus)
    }

    /// `settings_of` devolve os ajustes de um jogo da lista. O resultado é o jogo e o novo corte a gravar.
    pub fn tick(&mut self, memory: &SharedMemory, settings_of: impl Fn(&str) -> Option<LimitSettings>) -> Option<(String, i32)> {
        let now = self.clock.elapsed().as_secs_f64();
        let tunable = |executable: &str| settings_of(executable).filter(LimitSettings::is_precise);
        let Some(game) = &mut self.game else {
            let foreground = foreground_process_id();
            let live = memory.games().into_iter().find(|game| game.process_id == foreground)?;
            let settings = tunable(&live.executable)?;
            self.is_learning = settings.latency_cut == 0 && self.choices.get(&live.process_id).is_none_or(|&made| made < MAXIMUM_CHOICES);
            let probe = WorkProbe::new(&live);
            self.game = Some(Attached { executable: live.executable, process_id: live.process_id, probe, work_ms: Vec::new(), trial: None, focused_seconds: 0.0, has_focus: true, last_tick: now, next_decision: now });
            return None;
        };

        let elapsed = now - std::mem::replace(&mut game.last_tick, now);
        let foreground = foreground_process_id();
        game.has_focus = foreground == game.process_id;
        if !game.has_focus {
            // Fora de foco o jogo muda de ritmo, e a medição dele não vale. Outro jogo no lugar dele começa do zero.
            let live = memory.games();
            let is_live = |process_id: u32| live.iter().any(|game| game.process_id == process_id);
            if !is_live(game.process_id) || is_live(foreground) {
                self.game = None;
            }
            return None;
        }
        game.focused_seconds += elapsed;
        if self.is_learning {
            game.work_ms.extend(game.probe.new_frame_ms(memory));
        }
        if now < game.next_decision {
            return None;
        }
        game.next_decision = now + DECISION_SECONDS;

        let Some(settings) = tunable(&game.executable) else {
            self.game = None;
            return None;
        };
        let seconds = game.focused_seconds;
        if let Some(trial) = game.trial {
            let cut = game.judge(trial, memory, &settings)?;
            return Some((game.executable.clone(), cut));
        }
        let late_share = game.probe.late_share(memory, settings.target_ms(), JUDGED_SECONDS, LATE_RATIO)?;
        let cut = if settings.latency_cut > 0 {
            (seconds >= SETTLING_SECONDS && late_share >= HARMFUL_LATE_SHARE).then_some(0)?
        } else if !self.is_learning {
            return None;
        } else {
            if seconds >= LEARNING_SECONDS && game.work_ms.is_empty() {
                self.is_learning = false;
                self.choices.insert(game.process_id, MAXIMUM_CHOICES);
                let late_share = game.probe.late_share(memory, settings.target_ms(), TRIAL_SECONDS, TRIAL_LATE_RATIO)?;
                if late_share > TRIAL_LATE_SHARE {
                    return None;
                }
                game.trial = Some(Trial { step: 0, fps: settings.fps });
                game.focused_seconds = 0.0;
                return Some((game.executable.clone(), TRIAL_CUTS[0]));
            }
            let has_learned = seconds >= LEARNING_SECONDS && game.work_ms.len() >= MINIMUM_SAMPLES;
            if !has_learned {
                self.is_learning = seconds < GIVE_UP_SECONDS;
                return None;
            }
            self.is_learning = false;
            *self.choices.entry(game.process_id).or_default() += 1;
            if late_share >= STEADY_LATE_SHARE {
                return None;
            }
            Some(cut_for(&mut game.work_ms, settings.target_ms())).filter(|&cut| cut >= SMALLEST_USEFUL_CUT)?
        };
        self.is_learning = cut == 0 && self.choices.get(&game.process_id).is_none_or(|&made| made < MAXIMUM_CHOICES);
        game.work_ms = Vec::new();
        game.focused_seconds = 0.0;
        Some((game.executable.clone(), cut))
    }
}

impl Attached {
    /// O próximo corte: um maior se este não atrasou nada, o anterior se atrasou, ou `None` enquanto não se sabe.
    fn judge(&mut self, trial: Trial, memory: &SharedMemory, settings: &LimitSettings) -> Option<i32> {
        if settings.fps != trial.fps {
            self.trial = None;
            return None;
        }
        let judged_seconds = self.focused_seconds - SETTLING_SECONDS;
        if judged_seconds < 1.0 {
            return None;
        }
        let late_share = self.probe.late_share(memory, settings.target_ms(), judged_seconds, TRIAL_LATE_RATIO)?;
        let is_over = self.focused_seconds >= TRIAL_SECONDS;
        if late_share > FAILED_LATE_SHARE || is_over && late_share > TRIAL_LATE_SHARE {
            self.trial = None;
            self.focused_seconds = 0.0;
            return Some(trial.proven_cut());
        }
        if !is_over {
            return None;
        }
        self.focused_seconds = 0.0;
        self.trial = Some(Trial { step: trial.step + 1, ..trial }).filter(|next| next.step < TRIAL_CUTS.len());
        self.trial.map(|next| TRIAL_CUTS[next.step])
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
