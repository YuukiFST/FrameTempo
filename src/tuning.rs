//! Lowers the latency of the foreground game, with no user action and without risking its pace.

use crate::gpu::QueueWatch;
use crate::live::{FrameTimes, SharedMemory, WorkProbe};
use crate::settings::{LimitSettings, MAXIMUM_LATENCY_CUT};
use std::collections::HashMap;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Play time measured before choosing: a few seconds may be just the menu, much lighter than the match.
const LEARNING_SECONDS: f64 = 30.0;
/// In a very slow game samples take long to arrive, and looking for them forever would take CPU from it.
const GIVE_UP_SECONDS: f64 = 2.0 * LEARNING_SECONDS;
const MINIMUM_SAMPLES: usize = 600;
const DECISION_SECONDS: f64 = 0.5;
const MAXIMUM_STEP_SECONDS: f64 = 2.0;
/// The work of the heaviest frames, with room for the scene to get worse. With 0.99, a game with one spike every 200 frames
/// started delivering one late frame per second; this way it stays as punctual as without a cut.
const PERCENTILE: f64 = 0.998;
const MARGIN: f64 = 1.05;
const SAFETY_MS: f64 = 0.1;
const SMALLEST_USEFUL_CUT: i32 = 4;
/// A game already this late has no slack to give.
const STEADY_LATE_SHARE: f64 = 0.02;
const HARMFUL_LATE_SHARE: f64 = 0.04;
const LATE_RATIO: f64 = 1.15;
/// After a change or a return to the game, the frames in the RTSS memory are still the ones from before it.
const SETTLING_SECONDS: f64 = 5.0;
const JUDGED_SECONDS: f64 = 3.0;
/// An average this close to the target means the game holds the limit, even when single frames vary.
const HELD_RATIO: f64 = 1.02;
/// Work that no longer fits in the time a cut leaves makes every frame a little slow, so FPS drops with no frame late enough to stand out.
const CUT_HELD_RATIO: f64 = 1.005;
/// How long a cut goes without the driver's report before it is taken back.
const REPORT_SECONDS: f64 = 17.0;
/// The cut is judged for as long as the game runs, so each group must be large enough for chance alone not to condemn it.
const MINIMUM_CHECKED: usize = 1000;
const OVERRUN_MS: f64 = 0.5;
const HARMFUL_OVERRUN_SHARE: f64 = 0.01;
/// The second covers the common case of the first having measured only the menu.
const MAXIMUM_CHOICES: u32 = 2;

/// What to write in the game's profile.
#[derive(Clone, Copy)]
pub enum Tuning {
    LatencyCut(i32),
    GpuRelief(bool),
}

struct Attached {
    executable: String,
    process_id: u32,
    /// The limit the measurements below were taken with.
    fps: f64,
    probe: WorkProbe,
    work_ms: Vec<f64>,
    /// How far each frame went past the time the current cut leaves for it.
    overruns_ms: Vec<f64>,
    last_frame: Option<FrameTimes>,
    queue: QueueWatch,
    /// How long the game has been in the foreground since the last change. Leaving it pauses, without losing what was measured.
    focused_seconds: f64,
    /// The same, but starting again on every return to the game.
    settled_seconds: f64,
    has_focus: bool,
    last_tick: f64,
    last_decision: f64,
    next_decision: f64,
}

/// Decides how much of the wait can come before input. Each change makes RTSS reread the profile inside the game, which costs
/// one frame of about 48 ms, so an open game gets at most `MAXIMUM_CHOICES` choices, each with one return to zero if
/// frames run late. The cut stays in the profile and applies from the start next time.
pub struct AutoTuner {
    clock: Instant,
    game: Option<Attached>,
    /// How many choices each process has had, counting the ones that changed nothing.
    choices: HashMap<u32, u32>,
    /// The current game is still being measured for a choice.
    is_learning: bool,
    /// The current game has a cut, which is checked for as long as it runs: a match can be much heavier than its menu.
    is_checking: bool,
}

impl AutoTuner {
    pub fn new() -> Self {
        Self { clock: Instant::now(), game: None, choices: HashMap::new(), is_learning: false, is_checking: false }
    }

    /// Only learning and checking need frequent readings.
    pub fn is_sampling(&self) -> bool {
        (self.is_learning || self.is_checking) && self.game.as_ref().is_some_and(|game| game.has_focus)
    }

    /// `settings_of` returns the settings of a game on the list. The result is the game and what to write in its profile.
    pub fn tick(&mut self, memory: &SharedMemory, settings_of: impl Fn(&str) -> Option<LimitSettings>) -> Option<(String, Tuning)> {
        let now = self.clock.elapsed().as_secs_f64();
        let tunable = |executable: &str| settings_of(executable).filter(LimitSettings::is_precise);
        let Some(game) = &mut self.game else {
            let foreground = foreground_process_id();
            let live = memory.games().into_iter().find(|game| game.process_id == foreground)?;
            let settings = tunable(&live.executable)?;
            self.is_learning = settings.latency_cut == 0 && self.choices.get(&live.process_id).is_none_or(|&made| made < MAXIMUM_CHOICES);
            self.is_checking = settings.latency_cut > 0;
            let probe = WorkProbe::new(&live);
            self.game = Some(Attached {
                executable: live.executable,
                process_id: live.process_id,
                fps: settings.fps,
                probe,
                work_ms: Vec::new(),
                overruns_ms: Vec::new(),
                last_frame: None,
                queue: QueueWatch::default(),
                focused_seconds: 0.0,
                settled_seconds: 0.0,
                has_focus: true,
                last_tick: now,
                last_decision: now,
                next_decision: now,
            });
            return None;
        };

        let elapsed = now - std::mem::replace(&mut game.last_tick, now);
        let foreground = foreground_process_id();
        game.has_focus = foreground == game.process_id;
        if !game.has_focus {
            // Out of focus the game changes pace, and measuring it is worthless. Another game in its place starts from zero.
            let live = memory.games();
            let is_live = |process_id: u32| live.iter().any(|game| game.process_id == process_id);
            if !is_live(game.process_id) || is_live(foreground) {
                self.game = None;
            } else {
                game.settled_seconds = 0.0;
            }
            return None;
        }
        game.focused_seconds += elapsed;
        game.settled_seconds += elapsed;
        if let Some(frame) = game.probe.new_frame(memory) {
            game.last_frame = Some(frame);
            if self.is_learning {
                game.work_ms.push(frame.work_ms());
            }
            if self.is_checking && game.settled_seconds >= SETTLING_SECONDS {
                let settings = settings_of(&game.executable)?;
                game.overruns_ms.push(frame.latency_ms - settings.target_ms() * (1.0 - f64::from(settings.latency_cut) / 100.0));
            }
        }
        if now < game.next_decision {
            return None;
        }
        game.next_decision = now + DECISION_SECONDS;

        let Some(settings) = tunable(&game.executable) else {
            self.game = None;
            return None;
        };
        if std::mem::replace(&mut game.fps, settings.fps) != settings.fps {
            // Frames on time for the old limit would look late for a higher one.
            game.start_over();
            return None;
        }
        if let Some(is_relieving) = game.watch_queue(memory, &settings, now) {
            // Whatever was measured with the card at its limit says nothing about the game without it.
            game.start_over();
            return Some((game.executable.clone(), Tuning::GpuRelief(is_relieving)));
        }
        if settings.is_relieving_gpu || game.last_frame.is_some_and(|frame| frame.is_queued()) {
            game.start_over();
            return None;
        }
        if game.settled_seconds < SETTLING_SECONDS {
            return None;
        }
        let seconds = game.focused_seconds;
        let late_share = game.probe.late_share(memory, settings.target_ms(), JUDGED_SECONDS, LATE_RATIO)?;
        let cut = if settings.latency_cut > 0 {
            // Without the driver's report nothing would show a cut that makes frames uneven on screen.
            let is_unreported = seconds >= REPORT_SECONDS && game.last_frame.is_none();
            let is_slow = game.probe.average_ms(memory, settings.target_ms(), JUDGED_SECONDS) > settings.target_ms() * CUT_HELD_RATIO;
            (is_unreported || is_slow || late_share >= HARMFUL_LATE_SHARE || game.overruns()).then_some(0)?
        } else if !self.is_learning {
            self.is_checking = false;
            return None;
        } else {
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
        self.is_checking = cut > 0;
        game.start_over();
        Some((game.executable.clone(), Tuning::LatencyCut(cut)))
    }
}

impl Attached {
    fn start_over(&mut self) {
        self.work_ms = Vec::new();
        self.overruns_ms = Vec::new();
        self.focused_seconds = 0.0;
        self.settled_seconds = 0.0;
    }

    /// Whether to start or stop lending the game to Reflex. Only the NVIDIA driver reports the queue, and only there Reflex exists.
    fn watch_queue(&mut self, memory: &SharedMemory, settings: &LimitSettings, now: f64) -> Option<bool> {
        // Time out of focus does not count.
        let elapsed = (now - std::mem::replace(&mut self.last_decision, now)).min(MAXIMUM_STEP_SECONDS);
        let is_queued = self.last_frame?.is_queued();
        let is_at_limit = self.probe.average_ms(memory, settings.target_ms(), JUDGED_SECONDS) <= settings.target_ms() * HELD_RATIO;
        self.queue.observe(elapsed, settings.is_relieving_gpu, is_queued, is_at_limit)
    }

    /// Whether the graphics card often finishes after the moment the frame should be on screen.
    fn overruns(&mut self) -> bool {
        if self.overruns_ms.len() < MINIMUM_CHECKED {
            return false;
        }
        let overruns = std::mem::take(&mut self.overruns_ms);
        let harmful = overruns.iter().filter(|&&ms| ms > OVERRUN_MS).count();
        harmful as f64 / overruns.len() as f64 > HARMFUL_OVERRUN_SHARE
    }
}

fn cut_for(work_ms: &mut [f64], target_ms: f64) -> i32 {
    work_ms.sort_by(f64::total_cmp);
    let slow_ms = work_ms[(work_ms.len() as f64 * PERCENTILE) as usize] * MARGIN + SAFETY_MS;
    ((100.0 * (1.0 - slow_ms / target_ms)).floor() as i32).clamp(0, MAXIMUM_LATENCY_CUT)
}

fn foreground_process_id() -> u32 {
    let mut process_id = 0;
    // SAFETY: queries the window, without opening the game's process.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process_id) };
    process_id
}
