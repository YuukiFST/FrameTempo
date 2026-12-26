//! Decides when each frame leaves the game and when the next one starts.
//!
//! A finished frame waits before Present until its turn, so frames come out evenly. The rest of the wait moves to after Present,
//! before the game reads its input for the next frame, so that only the time the frame needs passes between input and screen.

use crate::clock::{MS, US, Waiter, now};
use crate::gpu::Timeline;
use crate::reserve::{Reserve, Reserved};
use std::collections::VecDeque;

/// After a late frame the following ones leave earlier by this share of the period, which no one can see, until the
/// lost time is recovered. Leaving all at once would put a short frame after each long one.
const CATCH_UP: f64 = 0.003;
/// Time lost beyond this many frames stays lost: it was a loading screen, not a slow frame.
const LARGEST_DEBT: i64 = 2;
/// How long the card takes to go from one frame to the next that is already there. More than this, it was waiting for the game.
const HANDOVER_NS: f64 = 40.0 * US as f64;

/// Windows lets a game queue 16 frames at most. With more than that waiting, the card stopped answering, as when the driver restarts.
const LARGEST_QUEUE: usize = 16;

struct Pending {
    frame: u64,
    scheduled: i64,
    started: i64,
    ready: i64,
    released: i64,
    is_beat: bool,
}

/// Keeps frames from piling up in front of a card that cannot keep up: the next frame only starts when the card is
/// about to need it.
struct Queue {
    finished_at: i64,
    finished_frame: u64,
    /// The average time between two finished frames.
    interval: f64,
    /// How long before the card is free the next frame has to start.
    lead: f64,
    has_settled: bool,
}

impl Queue {
    fn new() -> Self {
        Self { finished_at: 0, finished_frame: 0, interval: 0.0, lead: f64::MAX, has_settled: false }
    }

    fn finish(&mut self, frame: u64, at: i64) {
        const SMOOTHING: f64 = 0.1;
        /// Past both of these, the time went to a pause of the game. Taken for the card's, it would hold the next frames too.
        const LARGEST_GROWTH: f64 = 4.0;
        const PAUSE: f64 = 20.0 * MS as f64;
        if self.finished_frame > 0 && frame > self.finished_frame {
            let interval = (at - self.finished_at) as f64 / (frame - self.finished_frame) as f64;
            let interval = if self.interval == 0.0 { interval } else { interval.min((LARGEST_GROWTH * self.interval).max(PAUSE)) };
            self.interval = if self.interval == 0.0 { interval } else { self.interval + SMOOTHING * (interval - self.interval) };
        }
        (self.finished_frame, self.finished_at) = (frame, at);
    }

    /// The card stood still for `idle` waiting for a frame. A frame that comes to the card late is seen as a stutter, so one
    /// of them is answered at once and the lead comes back slowly: only a few frames in a thousand arrive late.
    fn adjust(&mut self, idle: i64) {
        /// Until the first late frame, there is still the initial guess to get away from.
        const FIRST_RETURN: f64 = 0.01;
        const RETURN: f64 = 0.0004;
        /// Without it the lead would be back at the edge a few frames later, and one frame in 20 would come late.
        const MARGIN: f64 = 0.4 * MS as f64;
        let largest = 2.0 * self.interval;
        let excess = idle as f64 - HANDOVER_NS;
        if excess > 0.0 {
            (self.lead, self.has_settled) = (self.lead + excess + MARGIN, true);
        } else {
            self.lead *= 1.0 - if self.has_settled { RETURN } else { FIRST_RETURN };
        }
        if self.lead >= largest {
            // The card is not the one setting the pace.
            (self.lead, self.has_settled) = (largest, false);
        }
    }

    /// When to start the next frame, with `waiting` frames still on the card.
    fn start(&self, waiting: usize) -> i64 {
        if waiting == 0 || self.finished_frame == 0 {
            return 0;
        }
        self.finished_at + (waiting as f64 * self.interval - self.lead) as i64
    }
}

/// What the player asked for.
#[derive(Clone, Copy)]
pub struct Limit {
    /// The time each frame should take, in nanoseconds; 0 means no limit.
    pub period: i64,
    /// Every frame leaves as soon as it is ready. Only the start of the next one waits.
    pub is_async: bool,
}

/// What the last frame was like, for FrameTempo to show.
pub struct Report {
    pub released: i64,
    pub latency: Option<i64>,
    pub reserve: i64,
}

pub struct Pacer {
    waiter: Waiter,
    reserve: Reserve,
    queue: Queue,
    timeline: Option<Box<dyn Timeline>>,
    pending: VecDeque<Pending>,
    frame: u64,
    /// How many followed frames in a row the card finished as soon as it got them.
    light_frames: u32,
    /// The frame being presented: when the game finished it and when it is due out.
    ready: i64,
    due: Option<i64>,
    is_followed: bool,
    /// When the last frame was due out, or left if it was late.
    released: Option<i64>,
    debt: i64,
    /// When the last frame should have started, in async.
    turn: i64,
    scheduled: i64,
    started: i64,
    reserved: Reserved,
}

impl Pacer {
    pub fn new(timeline: Option<Box<dyn Timeline>>) -> Self {
        Self {
            waiter: Waiter::new(),
            reserve: Reserve::new(),
            queue: Queue::new(),
            timeline,
            pending: VecDeque::new(),
            frame: 0,
            light_frames: 0,
            ready: 0,
            due: None,
            is_followed: false,
            released: None,
            debt: 0,
            turn: 0,
            scheduled: 0,
            started: 0,
            reserved: Reserved { time: 0, is_beat: false },
        }
    }

    /// Watches the card through a new timeline, keeping what was learned about the game.
    pub fn follow(&mut self, timeline: Option<Box<dyn Timeline>>) {
        (self.timeline, self.queue, self.light_frames) = (timeline, Queue::new(), 0);
        self.pending.clear();
    }

    /// Holds the finished frame until its turn.
    /// Nothing but the wait's end may come between it and Present, or its duration would show up in the pace.
    pub fn before_present(&mut self, Limit { period, is_async }: Limit) {
        self.ready = now();
        self.frame += 1;
        if period == 0 {
            (self.due, self.debt) = (None, 0);
            self.pending.clear();
            return;
        }
        self.is_followed = self.follows(self.frame) && self.timeline.as_mut().is_some_and(|timeline| timeline.end(self.frame));
        self.due = self.released.filter(|_| !is_async).map(|last| last + period - self.debt.min((period as f64 * CATCH_UP) as i64));
        if let Some(due) = self.due.filter(|&due| self.ready < due) {
            self.waiter.until(due);
        }
    }

    /// Notes how the frame went and holds the next one, which has not read its input yet, until it is time to start it.
    pub fn after_present(&mut self, Limit { period, is_async }: Limit) -> Report {
        if period == 0 {
            (self.released, self.started) = (None, 0);
            return Report { released: self.ready, latency: None, reserve: 0 };
        }
        let due = self.due.unwrap_or(self.ready);
        let released = self.ready.max(due);
        if let Some(last) = self.released {
            self.debt = if is_async { 0 } else { (self.debt + released - last - period).clamp(0, LARGEST_DEBT * period) };
        }
        self.released = Some(released);

        let mut latency = None;
        if self.started > 0 {
            let current = Pending { frame: self.frame, scheduled: self.scheduled, started: self.started, ready: self.ready, released, is_beat: self.reserved.is_beat };
            if self.is_followed {
                self.pending.push_back(current);
                if self.pending.len() > LARGEST_QUEUE {
                    self.follow(None);
                }
            } else {
                latency = Some(self.settle(&current, self.ready, period));
            }
        }
        if self.follows(self.frame + 1)
            && let Some(timeline) = &mut self.timeline
        {
            timeline.begin(self.frame + 1);
        }
        latency = self.settle_finished(period).or(latency);
        self.reserved = self.reserve.next(released + period, period);
        let report = Report { released, latency, reserve: self.reserved.time };

        let returned = now();
        // In async the turns keep the average, however long each frame takes. Time a slow frame lost stays lost.
        self.turn = (self.turn + period).clamp(returned - period, returned + period);
        let wanted = if is_async { self.turn } else { released + period - self.reserved.time };
        let free = self.queue.start(self.pending.len());
        let start = wanted.max(free);
        // A wrong forecast of the card must not stop the game for longer than a frame of its own.
        let latest = returned + period.max(self.queue.interval as i64).min(100 * MS);
        let start = start.min(latest);
        self.scheduled = if start <= returned {
            returned
        } else if free > wanted {
            // The card sets the pace, and it has a frame to draw meanwhile.
            self.waiter.near(start)
        } else if is_async {
            // Nothing waits after this one, so an inexact wake would show up in the pace.
            self.waiter.until(start);
            start
        } else {
            self.waiter.start(start)
        };
        self.started = now();
        if !is_async {
            self.waiter.arm(released + period);
        }
        report
    }

    /// Following a frame costs the game a few microseconds, so a card with nothing to do is only looked at now and then.
    fn follows(&self, frame: u64) -> bool {
        const LIGHT_AFTER: u32 = 250;
        const LIGHT_STEP: u64 = 8;
        self.light_frames < LIGHT_AFTER || frame.is_multiple_of(LIGHT_STEP)
    }

    /// Learns from the frames the card has finished since the last call and returns the latency of the newest.
    fn settle_finished(&mut self, period: i64) -> Option<i64> {
        /// Shorter than this is only the time it takes to send a frame.
        const SENDING: i64 = 500 * US;
        let timeline = self.timeline.as_mut()?;
        let mut longest_idle = 0;
        while let Some(idle) = timeline.idle_ns() {
            self.queue.adjust(idle);
            longest_idle = longest_idle.max(idle);
        }
        let mut latency = None;
        for (frame, at) in timeline.finished() {
            // A game that sends the first part of a frame early hides that the card then waited for the rest.
            if let Some(pending) = self.pending.iter().find(|pending| pending.frame == frame && frame == self.queue.finished_frame + 1) {
                let hidden = pending.ready - self.queue.finished_at - longest_idle - SENDING;
                if hidden > 0 {
                    self.queue.adjust(hidden);
                }
            }
            self.queue.finish(frame, at);
            while let Some(pending) = self.pending.pop_front_if(|pending| pending.frame <= frame) {
                latency = Some(self.settle(&pending, at, period));
            }
        }
        latency
    }

    fn settle(&mut self, frame: &Pending, finished: i64, period: i64) -> i64 {
        const LIGHT: i64 = 200 * US;
        let is_light = finished - frame.ready < LIGHT;
        self.light_frames = if is_light { self.light_frames.saturating_add(1) } else { 0 };
        // So short a time is what it takes to hear from the card, not work of its own.
        self.reserve.observe(frame.started, if is_light { frame.ready } else { finished } - frame.scheduled, frame.is_beat, period);
        frame.released.max(finished) - frame.started
    }
}
