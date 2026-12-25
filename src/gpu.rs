//! The queue that forms in front of the graphics card when it cannot keep up.

/// A loading screen or a single heavy moment should not cost the game a slow frame.
const QUEUED_SECONDS: f64 = 10.0;
/// Longer than the way in: at the edge of what the card can do, Reflex is the safer side.
const RECOVERED_SECONDS: f64 = 20.0;
/// After this long, Reflex has either emptied the queue or does not work in this game.
const PROOF_SECONDS: f64 = 10.0;
/// Each change costs the game a slow frame, so a scene that keeps crossing the edge ends up staying in Reflex.
const MAXIMUM_CHANGES: u32 = 5;

/// Decides when Precise lends the game to Reflex, which keeps frames from piling up in front of a card at its limit.
/// The other limiters only wait when the game is early, so there they do nothing about that queue.
#[derive(Default)]
pub struct QueueWatch {
    queued_seconds: f64,
    recovered_seconds: f64,
    relieved_seconds: f64,
    changes: u32,
    is_useless: bool,
}

impl QueueWatch {
    /// `is_at_limit` is whether the game delivers the FPS it was limited to. Returns whether to start or stop using Reflex.
    pub fn observe(&mut self, elapsed: f64, is_relieving: bool, is_queued: bool, is_at_limit: bool) -> Option<bool> {
        // One frame is sampled at a time, so a stray one only sets the count back a little.
        self.queued_seconds = if is_queued { self.queued_seconds + elapsed } else { (self.queued_seconds - 2.0 * elapsed).max(0.0) };
        self.recovered_seconds = if is_at_limit { self.recovered_seconds + elapsed } else { 0.0 };
        self.relieved_seconds = if is_relieving { self.relieved_seconds + elapsed } else { 0.0 };
        let change = if is_relieving {
            self.is_useless |= self.relieved_seconds >= PROOF_SECONDS && self.queued_seconds >= PROOF_SECONDS / 2.0;
            let has_recovered = self.recovered_seconds >= RECOVERED_SECONDS && self.changes < MAXIMUM_CHANGES;
            (self.is_useless || has_recovered).then_some(false)
        } else {
            (!self.is_useless && !is_at_limit && self.queued_seconds >= QUEUED_SECONDS).then_some(true)
        };
        if change.is_some() {
            *self = Self { changes: self.changes + 1, is_useless: self.is_useless, ..Self::default() };
        }
        change
    }
}
