//! How much time to set aside for the next frame: enough for it to be ready on time, and no more, since the rest is latency.

use crate::beat::Beats;
use crate::clock::{MS, US};

const WINDOW: usize = 4096;
const BIN: i64 = 25 * US;
const BINS: usize = 1600;
/// Surprises go from this much under the expected work up to `BIN * BINS` over it.
const LOWEST: i64 = -10 * MS;
/// Until there are this many frames, the whole period is set aside.
const MINIMUM_SEEN: u32 = 200;
/// How many frames the reserve covers. The rest is late by a hair, inside `ALLOWANCE`.
const COVERED: f64 = 0.99;
const ALLOWANCE: i64 = 40 * US;
/// How fast each forecast follows the work. The slow one wins when frames are independent, the fast one when the load drifts.
const FOLLOWS: [f64; 3] = [0.05, 0.4, 0.9];
/// One spike should not move the forecast as if the scene had become that heavy.
const LARGEST_STEP: f64 = MS as f64;
/// A frame this late is still not visible as a late one.
const HARMLESS_LATE: i64 = 450 * US;
/// How much latency on every frame is worth one late frame fewer per frame. A rare spike is hidden only when that costs less:
/// one that shows up once in 200 frames can cost up to 15 ms.
const LATE_PRICE: f64 = 3000.0 * MS as f64;

/// Forecasts the work of the next frame and remembers how far it missed.
struct Forecast {
    follow: f64,
    expected: f64,
    surprises: Vec<u16>,
    counts: Vec<u16>,
    next: usize,
    seen: u32,
}

impl Forecast {
    fn new(follow: f64) -> Self {
        Self { follow, expected: -1.0, surprises: vec![0; WINDOW], counts: vec![0; BINS], next: 0, seen: 0 }
    }

    fn observe(&mut self, work: i64) {
        if self.expected < 0.0 {
            self.expected = work as f64;
        }
        let surprise = work as f64 - self.expected;
        let bin = ((surprise as i64 - LOWEST) / BIN).clamp(0, BINS as i64 - 1) as u16;
        if self.seen as usize == WINDOW {
            self.counts[self.surprises[self.next] as usize] -= 1;
        } else {
            self.seen += 1;
        }
        self.surprises[self.next] = bin;
        self.counts[bin as usize] += 1;
        self.next = (self.next + 1) % WINDOW;
        self.expected += self.follow * surprise.clamp(-LARGEST_STEP, LARGEST_STEP);
    }

    fn reserve(&self, period: i64) -> i64 {
        let after = |bin: usize| self.expected as i64 + LOWEST + (bin as i64 + 1) * BIN;
        let uncovered = (f64::from(self.seen) * (1.0 - COVERED)) as u32;
        let mut above = 0;
        let covered = (0..BINS).rev().find(|&bin| {
            above += u32::from(self.counts[bin]);
            above > uncovered
        });
        let usual = (after(covered.unwrap_or(BINS - 1)) + ALLOWANCE).clamp(0, period);

        // From hiding every spike down to hiding none, which leaves `late` frames out.
        let cost = |reserve: i64, late: u32| reserve as f64 + LATE_PRICE * f64::from(late) / f64::from(self.seen);
        let (mut late, mut best) = (0, (f64::MAX, usual));
        for bin in (0..BINS).rev().filter(|&bin| self.counts[bin] > 0) {
            let hidden = after(bin) - HARMLESS_LATE;
            if hidden <= usual {
                break;
            }
            if hidden <= period && cost(hidden, late) < best.0 {
                best = (cost(hidden, late), hidden);
            }
            late += u32::from(self.counts[bin]);
        }
        if cost(usual, late) <= best.0 { usual } else { best.1 }
    }
}

struct Forecasts {
    each: [Forecast; FOLLOWS.len()],
    /// The average reserve each forecast asks for; the one that asks for the least is used.
    asked: [f64; FOLLOWS.len()],
}

impl Forecasts {
    fn new() -> Self {
        Self { each: FOLLOWS.map(Forecast::new), asked: [0.0; FOLLOWS.len()] }
    }

    fn observe(&mut self, work: i64) {
        for forecast in &mut self.each {
            forecast.observe(work);
        }
    }

    fn seen(&self) -> u32 {
        self.each[0].seen
    }

    fn next(&mut self, period: i64) -> i64 {
        const SMOOTHING: f64 = 0.01;
        let mut best = (f64::MAX, period);
        for (forecast, asked) in self.each.iter().zip(&mut self.asked) {
            let reserve = forecast.reserve(period);
            *asked = if *asked == 0.0 { reserve as f64 } else { *asked + SMOOTHING * (reserve as f64 - *asked) };
            if *asked < best.0 {
                best = (*asked, reserve);
            }
        }
        best.1
    }
}

/// The time set aside for a frame.
#[derive(Clone, Copy)]
pub struct Reserved {
    pub time: i64,
    /// Whether it may be one of the heavy frames that come at even intervals.
    pub is_beat: bool,
}

pub struct Reserve {
    all: Forecasts,
    beats: Beats,
    /// Only the frames between the beats. A heavy frame that comes out of the beat counts here too, so a wrong beat is
    /// harmless: this reserve then grows to that of `all`.
    between: Forecasts,
    /// The time between the beats that `between` is about.
    interval: i64,
    /// The last reserve that counts every frame.
    largest: i64,
}

impl Reserve {
    pub fn new() -> Self {
        Self { all: Forecasts::new(), beats: Beats::default(), between: Forecasts::new(), interval: 0, largest: 0 }
    }

    /// `work` goes from the moment the frame was meant to start until it was ready, so it also covers a late wake.
    pub fn observe(&mut self, start: i64, work: i64, is_beat: bool, period: i64) {
        self.all.observe(work);
        self.beats.observe(start, work, self.largest, period);
        let Some(interval) = self.beats.interval() else { return };
        // A beat that was lost for a moment comes back with everything learned about it.
        if (interval - self.interval).abs() > period {
            self.between = Forecasts::new();
        }
        self.interval = interval;
        if !is_beat {
            self.between.observe(work);
        }
    }

    /// For the frame due out at `due`.
    pub fn next(&mut self, due: i64, period: i64) -> Reserved {
        /// Fewer frames would not show how rare the heavy ones out of the beat are.
        const MINIMUM_BETWEEN: u32 = 1000;
        if self.all.seen() < MINIMUM_SEEN {
            return Reserved { time: period, is_beat: false };
        }
        let time = self.all.next(period);
        self.largest = time;
        let is_beat = self.beats.expects(due - time, period);
        let is_between = !is_beat && self.beats.interval().is_some_and(|interval| (interval - self.interval).abs() <= period);
        let time = if is_between && self.between.seen() >= MINIMUM_BETWEEN { self.between.next(period).min(time) } else { time };
        Reserved { time, is_beat }
    }
}
