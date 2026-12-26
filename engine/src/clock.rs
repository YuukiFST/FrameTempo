//! Time in nanoseconds of the performance counter, and the two waits of the engine.

use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, HANDLE};

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY, THREAD_PRIORITY_TIME_CRITICAL, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForSingleObject};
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

/// Asks `timer` to go off `ahead` nanoseconds from now.
fn set(timer: HANDLE, ahead: i64) -> bool {
    // SAFETY: the call only reads the time passed.
    unsafe { SetWaitableTimer(timer, &-(ahead / 100), 0, None, None, false) }.is_ok()
}

/// Puts the thread ahead of the others while it waits, so that a busy PC does not hold up its wake. The game's own priority comes back
/// with the drop.
struct Urgent(i32);

impl Urgent {
    fn start() -> Option<Self> {
        /// THREAD_PRIORITY_ERROR_RETURN.
        const UNKNOWN: i32 = i32::MAX;
        // SAFETY: only the current thread is read and changed.
        let usual = unsafe { GetThreadPriority(GetCurrentThread()) };
        (usual != UNKNOWN && usual != THREAD_PRIORITY_TIME_CRITICAL.0).then(|| {
            // SAFETY: as above.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
            Self(usual)
        })
    }
}

impl Drop for Urgent {
    fn drop(&mut self) {
        // SAFETY: as in `start`.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(self.0)) };
    }
}

/// Sleeps on a high resolution timer and learns how it behaves on this PC.
pub struct Waiter {
    timer: Option<HANDLE>,
    ticks: Ticks,
    /// The timer set by `arm`, and the tick it should go off on.
    early: Option<HANDLE>,
    armed: Option<i64>,
    /// How late nearly every wake is when it was asked for from the tick before.
    next_spread: f64,
    /// How late the usual wake is, for when the ticks cannot be told.
    typical_late: f64,
    /// How long the recent waits in `start` would spin to end exactly on time.
    start_spin: f64,
}

// SAFETY: a timer handle can be used from any thread.
unsafe impl Send for Waiter {}

impl Waiter {
    pub fn new() -> Self {
        // SAFETY: an unnamed timer with default security.
        let create = || unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok();
        Self { timer: create(), early: create(), armed: None, next_spread: 40_000.0, ticks: Ticks { period: TICK, last: now(), spread: 100_000.0 }, typical_late: 250_000.0, start_spin: 0.0 }
    }

    /// Returns within a microsecond of `target`: sleeps for most of the time and spins the rest.
    pub fn until(&mut self, target: i64) {
        let _urgent = Urgent::start();
        let mut wake = self.sleep_early(target);
        // Anything that holds up a tick moves the ones after it, so a forecast several ticks ahead can be off by half a tick.
        // It aims a tick short, and from there the next one is known within `next_spread`.
        while let Some(last) = wake.filter(|last| last + (self.ticks.period + self.next_spread) as i64 <= target) {
            wake = self.sleep_to_next_tick(last);
        }
        while now() < target {
            std::hint::spin_loop();
        }
    }

    /// Sets the timer of the next `until` ahead of time. Set less than a tick before, it often misses that tick.
    pub fn arm(&mut self, target: i64) {
        /// How far off a forecast made a frame ahead can be.
        const MARGIN: i64 = 200 * US;
        const SHORTEST: i64 = 100 * US;
        let tick = self.ticks.before(target - MARGIN);
        let ahead = tick - (self.ticks.period / 2.0) as i64 - now();
        self.armed = self.early.filter(|&timer| ahead > SHORTEST && set(timer, ahead)).map(|_| tick);
    }

    /// Sleeps to a tick well before `target` and returns when it woke, or nothing when there was no time.
    fn sleep_early(&mut self, target: i64) -> Option<i64> {
        const WORTH_IT: i64 = 20 * US;
        if let (Some(tick), Some(timer)) = (self.armed.take(), self.early)
            && (now() + WORTH_IT..target).contains(&tick)
        {
            // SAFETY: the handle is ours and stays open while `self` lives.
            unsafe { WaitForSingleObject(timer, INFINITE) };
            let wake = now();
            self.ticks.learn(wake);
            return Some(wake);
        }
        self.sleep_to_tick(target - (self.next_spread + self.ticks.period) as i64).then(now)
    }

    /// Set right after waking on a tick, a timer due at once goes off on the next one.
    fn sleep_to_next_tick(&mut self, last: i64) -> Option<i64> {
        const STEP: f64 = 2_000.0;
        let timer = self.timer.filter(|&timer| set(timer, 100))?;
        // SAFETY: the handle is ours and stays open while `self` lives.
        unsafe { WaitForSingleObject(timer, INFINITE) };
        let wake = now();
        let error = (wake - last) as f64 - self.ticks.period;
        self.next_spread += if error > self.next_spread { STEP * NEARLY_EVERY } else { -STEP * (1.0 - NEARLY_EVERY) };
        self.next_spread = self.next_spread.clamp(20_000.0, TICK);
        self.ticks.learn(wake);
        Some(wake)
    }

    /// Waits until `target` to start a frame and returns the moment the wait was for. Exactly on time is less latency, but where most
    /// waits are too short to sleep they would all be spun, and then any moment less than a tick before does.
    pub fn start(&mut self, target: i64) -> i64 {
        /// What `until` needs to sleep, and how much it spins when it does: half a tick.
        const SLEEPABLE: i64 = 1_200 * US;
        const SHORT_SPIN: i64 = 250 * US;
        const LARGEST_SPIN: f64 = 400.0 * US as f64;
        const SMOOTHING: f64 = 0.01;
        let ahead = (target - now()).max(0);
        let spin = if ahead >= SLEEPABLE { SHORT_SPIN } else { ahead };
        self.start_spin += SMOOTHING * (spin as f64 - self.start_spin);
        if self.start_spin <= LARGEST_SPIN {
            self.until(target);
            return target;
        }
        self.near(target)
    }

    /// Sleeps and returns the moment the wait was for, less than a tick from `target`.
    pub fn near(&mut self, target: i64) -> i64 {
        let _urgent = Urgent::start();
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

    /// Returns whether there was time to sleep.
    fn sleep_to_tick(&mut self, latest: i64) -> bool {
        /// Windows misses about one in five ticks asked for from closer than this, and wakes on the following one.
        const CLOSEST: i64 = 400 * US;
        let tick = self.ticks.before(latest);
        let has_time = tick - now() >= CLOSEST;
        if has_time {
            // The timer goes off on the first tick after it is due, so it is due halfway from the one before.
            self.sleep_until(tick - (self.ticks.period / 2.0) as i64);
        }
        has_time
    }

    fn sleep_until(&mut self, due: i64) {
        const SHORTEST: i64 = 50 * US;
        let Some(timer) = self.timer else { return };
        let ahead = due - now();
        if ahead < SHORTEST {
            return;
        }
        if !set(timer, ahead) {
            return;
        }
        // SAFETY: the handle is ours and stays open while `self` lives.
        unsafe { WaitForSingleObject(timer, INFINITE) };
        let wake = now();
        self.ticks.learn(wake);
        self.learn((wake - due) as f64);
    }

    fn learn(&mut self, late: f64) {
        const TYPICAL_STEP: f64 = 4_000.0;
        const RANGE: std::ops::RangeInclusive<f64> = 0.0..=2_000_000.0;
        self.typical_late += if late > self.typical_late { TYPICAL_STEP } else { -TYPICAL_STEP };
        self.typical_late = self.typical_late.clamp(*RANGE.start(), *RANGE.end());
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        for timer in [self.timer, self.early].into_iter().flatten() {
            // SAFETY: created by `new` and not used after this.
            unsafe {
                let _ = CloseHandle(timer);
            }
        }
    }
}
