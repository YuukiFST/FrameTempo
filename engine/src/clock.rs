//! Time in nanoseconds of the performance counter, and the two waits of the engine.

use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForSingleObject};
use windows::core::PCWSTR;

pub const MS: i64 = 1_000_000;
pub const US: i64 = 1_000;

pub fn now() -> i64 {
    static FREQUENCY: OnceLock<i64> = OnceLock::new();
    let mut ticks = 0;
    // SAFETY: both calls only write to the variable passed, and never fail since Windows XP.
    let frequency = *FREQUENCY.get_or_init(|| unsafe {
        let mut frequency = 0;
        let _ = QueryPerformanceFrequency(&mut frequency);
        frequency.max(1)
    });
    unsafe {
        let _ = QueryPerformanceCounter(&mut ticks);
    }
    ticks / frequency * 1_000 * MS + ticks % frequency * 1_000 * MS / frequency
}

/// Asks Windows for its finest timer, half a millisecond, for this program only. Its ticks are what makes a wake predictable.
pub fn use_finest_timer() {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSetTimerResolution(wanted: u32, set: u8, current: *mut u32) -> i32;
    }
    const FINEST: u32 = 5_000;
    let mut current = 0;
    // SAFETY: the call only writes to `current`. When it fails, wakes are just harder to predict.
    unsafe { NtSetTimerResolution(FINEST, 1, &mut current) };
}

const TICK: f64 = 500_000.0;
/// Past this uncertainty the ticks are not worth following.
const LARGEST_SPREAD: f64 = 150_000.0;
/// How many of the wakes a learned margin covers.
const NEARLY_EVERY: f64 = 0.998;

/// Where the timer's ticks fall. A high resolution timer only wakes on one of them, so the next wake is known in advance.
struct Ticks {
    period: f64,
    last: i64,
    /// How far from the forecast nearly every wake falls.
    spread: f64,
}

impl Ticks {
    /// The last tick up to `time`.
    fn before(&self, time: i64) -> i64 {
        self.last + (((time - self.last) as f64 / self.period).floor() * self.period) as i64
    }

    fn learn(&mut self, wake: i64) {
        const STEP: f64 = 10_000.0;
        const FOLLOW: f64 = 0.2;
        const FOLLOW_PERIOD: f64 = 0.02;
        let elapsed = (wake - self.last) as f64;
        let count = (elapsed / self.period).round();
        let error = elapsed - count * self.period;
        self.spread += if error.abs() > self.spread { STEP * NEARLY_EVERY } else { -STEP * (1.0 - NEARLY_EVERY) };
        self.spread = self.spread.clamp(20_000.0, TICK / 2.0);
        // A wake far from every tick was held up by something else and says nothing about them.
        if error.abs() < LARGEST_SPREAD && (1.0..1000.0).contains(&count) {
            self.period = (self.period + FOLLOW_PERIOD * error / count).clamp(0.98 * TICK, 1.02 * TICK);
            self.last += (count * self.period + FOLLOW * error) as i64;
        } else {
            self.last = wake;
        }
    }
}

/// Sleeps on a high resolution timer and learns how it behaves on this PC.
pub struct Waiter {
    timer: Option<HANDLE>,
    ticks: Ticks,
    /// How late nearly every wake is, and the usual one, for when the ticks cannot be told.
    late: f64,
    typical_late: f64,
}

// SAFETY: a timer handle can be used from any thread.
unsafe impl Send for Waiter {}

impl Waiter {
    pub fn new() -> Self {
        // SAFETY: an unnamed timer with default security.
        let timer = unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok();
        Self { timer, ticks: Ticks { period: TICK, last: now(), spread: 100_000.0 }, late: 600_000.0, typical_late: 250_000.0 }
    }

    /// Returns within a microsecond of `target`: sleeps for most of the time and spins the rest.
    pub fn until(&mut self, target: i64) {
        if self.follows_ticks() {
            self.sleep_to_tick(target - self.ticks.spread as i64);
        } else {
            self.sleep_until(target - self.late as i64);
        }
        while now() < target {
            std::hint::spin_loop();
        }
    }

    /// Sleeps without spinning and returns the moment the wait was for: just before `target`, by less than a tick.
    pub fn before(&mut self, target: i64) -> i64 {
        if self.follows_ticks() {
            self.sleep_to_tick(target);
            return now();
        }
        self.sleep_until(target - self.typical_late as i64);
        target
    }

    fn follows_ticks(&self) -> bool {
        self.ticks.spread < LARGEST_SPREAD
    }

    fn sleep_to_tick(&mut self, latest: i64) {
        /// Windows misses about one in five ticks asked for from closer than this, and wakes on the following one.
        const CLOSEST: i64 = 400 * US;
        let tick = self.ticks.before(latest);
        if tick - now() >= CLOSEST {
            // The timer goes off on the first tick after it is due, so it is due halfway from the one before.
            self.sleep_until(tick - (self.ticks.period / 2.0) as i64);
        }
    }

    fn sleep_until(&mut self, due: i64) {
        const SHORTEST: i64 = 50 * US;
        let Some(timer) = self.timer else { return };
        let ahead = due - now();
        if ahead < SHORTEST {
            return;
        }
        let relative = -(ahead / 100);
        // SAFETY: the handle is ours and stays open while `self` lives.
        unsafe {
            if SetWaitableTimer(timer, &relative, 0, None, None, false).is_err() {
                return;
            }
            WaitForSingleObject(timer, INFINITE);
        }
        let wake = now();
        self.ticks.learn(wake);
        self.learn((wake - due) as f64);
    }

    fn learn(&mut self, late: f64) {
        const STEP: f64 = 40_000.0;
        const TYPICAL_STEP: f64 = 4_000.0;
        const RANGE: std::ops::RangeInclusive<f64> = 0.0..=2_000_000.0;
        self.late += if late > self.late { STEP * NEARLY_EVERY } else { -STEP * (1.0 - NEARLY_EVERY) };
        self.typical_late += if late > self.typical_late { TYPICAL_STEP } else { -TYPICAL_STEP };
        self.late = self.late.clamp(*RANGE.start(), *RANGE.end());
        self.typical_late = self.typical_late.clamp(*RANGE.start(), *RANGE.end());
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        if let Some(timer) = self.timer {
            // SAFETY: created by `new` and not used after this.
            unsafe {
                let _ = CloseHandle(timer);
            }
        }
    }
}
