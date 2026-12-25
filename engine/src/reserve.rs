//! How much time to set aside for the next frame: enough for it to be ready on time, and no more, since the rest is latency.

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
/// Front edge sync, which sets aside the whole period, still delivers on time a frame that exceeds it by this much.
const HIDDEN_LATE: i64 = 500 * US;
/// Fewer rare frames than this in the window are an accident, not something the game does.
const MINIMUM_RARE: u32 = 2;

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
        let expected = self.expected as i64;
        // Rare spikes that still fit in the period: front edge sync hides them, so the engine has to hide them too.
        let largest_hidden = ((period + HIDDEN_LATE - expected - LOWEST) / BIN).clamp(0, BINS as i64) as usize;
        let uncovered = (f64::from(self.seen) * (1.0 - COVERED)) as u32;
        let (mut above, mut hidden, mut spike, mut covered) = (0, 0, None, BINS - 1);
        for bin in (0..BINS).rev() {
            let count = u32::from(self.counts[bin]);
            if count == 0 {
                continue;
            }
            above += count;
            if bin < largest_hidden {
                hidden += count;
                if spike.is_none() && hidden >= MINIMUM_RARE {
                    spike = Some(bin);
                }
            }
            if above > uncovered {
                covered = bin;
                break;
            }
        }
        let after = |bin: usize| expected + LOWEST + (bin as i64 + 1) * BIN;
        let usual = after(covered) + ALLOWANCE;
        spike.map_or(usual, |bin| usual.max(after(bin) - HARMLESS_LATE))
    }
}

pub struct Reserve {
    forecasts: [Forecast; FOLLOWS.len()],
    /// The average reserve each forecast asks for; the one that asks for the least is used.
    asked: [f64; FOLLOWS.len()],
}

impl Reserve {
    pub fn new() -> Self {
        Self { forecasts: FOLLOWS.map(Forecast::new), asked: [0.0; FOLLOWS.len()] }
    }

    /// `work` goes from the moment the frame was meant to start until it was ready, so it also covers a late wake.
    pub fn observe(&mut self, work: i64) {
        for forecast in &mut self.forecasts {
            forecast.observe(work);
        }
    }

    pub fn next(&mut self, period: i64) -> i64 {
        const SMOOTHING: f64 = 0.01;
        if self.forecasts[0].seen < MINIMUM_SEEN {
            return period;
        }
        let mut best = (f64::MAX, period);
        for (forecast, asked) in self.forecasts.iter().zip(&mut self.asked) {
            let reserve = forecast.reserve(period).clamp(0, period);
            *asked = if *asked == 0.0 { reserve as f64 } else { *asked + SMOOTHING * (reserve as f64 - *asked) };
            if *asked < best.0 {
                best = (*asked, reserve);
            }
        }
        best.1
    }
}
