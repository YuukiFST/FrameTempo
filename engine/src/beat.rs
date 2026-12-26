//! Finds the heavy frames that come at even intervals, such as those of a game that runs its physics or redraws part of its
//! interface a fixed number of times per second. Knowing when the next one comes, only it needs time set aside for it.

use crate::clock::{MS, US};
use std::collections::VecDeque;

/// How many heavy frames in a row have to come at the same interval before the next is expected.
const CONFIRMED: usize = 8;
/// How many of the last heavy frames to look at, with some of them out of the beat.
const REMEMBERED: usize = 48;
/// How many of the last heavy frames the previous one of the beat can be among.
const CANDIDATES: usize = 6;
/// Closer than this many frames, there would be no light frames in between worth telling apart.
const CLOSEST: i64 = 3;
/// After this many beats without a heavy frame, the game stopped having them.
const LARGEST_SILENCE: u32 = 8;

/// The usual work of a frame, and how far below it the lighter ones are, which no heavy frame affects.
#[derive(Default)]
struct Usual {
    middle: f64,
    low: f64,
    seen: u32,
}

impl Usual {
    /// Returns whether `work` stands out: far enough from the usual to be one of the frames that make `reserve` as large as it is.
    fn stands_out(&mut self, work: i64, reserve: i64) -> bool {
        const SMALLEST_STEP: f64 = 10.0 * US as f64;
        const FIRST_STEP: f64 = 10.0 * MS as f64;
        const LEAST: f64 = 0.25 * MS as f64;
        const SPREADS: f64 = 4.0;
        let work = work as f64;
        let stands_out = work > self.middle + LEAST.max(SPREADS * (self.middle - self.low)).max((reserve as f64 - self.middle) / 2.0);
        // Large at first, to get away from the guess and from the frames of a game that is still opening.
        self.seen = self.seen.saturating_add(1);
        let step = SMALLEST_STEP.max(FIRST_STEP / f64::from(self.seen));
        // Each settles where the steps up and down cancel out: with half of the frames below it, and with a quarter.
        self.middle += step * if work > self.middle { 0.5 } else { -0.5 };
        self.low += step * if work > self.low { 0.25 } else { -0.75 };
        stands_out
    }
}

struct Beat {
    /// When the last heavy frame started, and when it should have if it did not come.
    heard: i64,
    last: i64,
    gaps: VecDeque<i64>,
    silent: u32,
    /// The recent share of the heavy frames that came when they were expected.
    explained: f64,
}

impl Beat {
    /// How long after the last heavy frame the next can come: the game starts it in the first frame after its time is up.
    fn window(&self, period: i64) -> (i64, i64) {
        let (shortest, longest) = self.gaps.iter().fold((i64::MAX, 0), |(low, high), &gap| (low.min(gap), high.max(gap)));
        // A time that is not a whole number of frames falls on one frame or the next, even if the last gaps were by chance all alike.
        let unseen = if longest - shortest < period / 2 { period } else { 0 };
        (shortest - unseen - period / 2, longest + unseen + period / 2)
    }

    fn interval(&self) -> i64 {
        self.gaps.iter().sum::<i64>() / self.gaps.len() as i64
    }
}

#[derive(Default)]
pub struct Beats {
    usual: Usual,
    /// When the last heavy frames started, the newest first.
    heavy: VecDeque<i64>,
    beat: Option<Beat>,
}

impl Beats {
    /// The time between two heavy frames, while they keep coming.
    pub fn interval(&self) -> Option<i64> {
        self.beat.as_ref().map(Beat::interval)
    }

    /// Whether a frame that starts at `start` may be a heavy one.
    pub fn expects(&mut self, start: i64, period: i64) -> bool {
        let Some(beat) = &mut self.beat else { return false };
        let (from, to) = beat.window(period);
        while start > beat.last + to {
            beat.silent += 1;
            if beat.silent > LARGEST_SILENCE {
                self.beat = None;
                return false;
            }
            beat.last += beat.interval();
        }
        start >= beat.last + from
    }

    pub fn observe(&mut self, start: i64, work: i64, reserve: i64, period: i64) {
        /// With fewer than this, the beat is a coincidence.
        const LEAST_EXPLAINED: f64 = 0.5;
        const SMOOTHING: f64 = 0.1;
        if !self.usual.stands_out(work, reserve) {
            return;
        }
        self.heavy.push_front(start);
        self.heavy.truncate(REMEMBERED);
        let Some(beat) = &mut self.beat else {
            self.beat = self.find(period);
            return;
        };
        // Near enough to be the same beat, even when chance made the last gaps all alike.
        let interval = beat.interval();
        let is_beat = |gap: i64| 2 * (gap - interval).abs() <= 3 * period;
        let (since_heard, since_expected) = (start - beat.heard, start - beat.last);
        // The card can finish a frame after the next was planned, which by then took this beat for silent.
        let is_explained = is_beat(since_expected) || (beat.silent > 0 && since_expected.abs() <= 2 * period);
        beat.explained += SMOOTHING * (f64::from(u8::from(is_explained)) - beat.explained);
        if is_explained {
            if is_beat(since_heard) {
                beat.gaps.push_front(since_heard);
                beat.gaps.truncate(CONFIRMED);
            }
            (beat.last, beat.heard, beat.silent) = (start, start, 0);
        } else if beat.explained < LEAST_EXPLAINED {
            self.beat = None;
        }
    }

    fn find(&self, period: i64) -> Option<Beat> {
        let newest = *self.heavy.front()?;
        self.heavy.iter().skip(1).take(CANDIDATES).map(|&time| newest - time).filter(|&gap| gap >= CLOSEST * period).find_map(|gap| {
            let mut last = newest;
            let mut gaps = VecDeque::with_capacity(CONFIRMED + 1);
            while gaps.len() < CONFIRMED {
                let previous = *self.heavy.iter().min_by_key(|&&time| (last - gap - time).abs())?;
                if (last - gap - previous).abs() > period + period / 4 {
                    return None;
                }
                gaps.push_back(last - previous);
                last = previous;
            }
            // Among many heavy frames any interval would seem to repeat.
            let seen = self.heavy.iter().filter(|&&time| time >= last).count();
            (seen <= CONFIRMED + CONFIRMED / 2).then_some(Beat { heard: newest, last: newest, gaps, silent: 0, explained: 1.0 })
        })
    }
}
