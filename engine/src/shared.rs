//! What FrameTempo and the engine tell each other through shared memory. Both programs compile this file.
//! The engine creates the mapping inside the game, so it outlives FrameTempo and a reopened one finds it again.

use std::sync::atomic::{AtomicU32, AtomicU64};

pub const MAGIC: u32 = 0x4554_5246; // 'FRTE'
/// A FrameTempo that finds another version in an open game leaves that game alone until it restarts.
pub const VERSION: u32 = 2;
/// Divided evenly by the blocks the window draws.
pub const INTERVALS: usize = 1024;

#[repr(C)]
pub struct Shared {
    /// Written last by the engine: the rest is only valid once it is there.
    pub magic: AtomicU32,
    pub version: AtomicU32,
    /// The bits of an `f64` in nanoseconds per frame, or 0 for no limit. FrameTempo writes this field and the next.
    pub period: AtomicU64,
    /// Not 0 to let each frame out as soon as it is ready, for the lowest latency, instead of on an even pace.
    pub is_async: AtomicU32,
    /// The FPS source: 0 before the first frame, then the number of a graphics API.
    pub api: AtomicU32,
    /// How many frames the engine has seen; also the next position in `intervals_us`.
    pub frames: AtomicU32,
    /// The QPC time of the last frame, in nanoseconds.
    pub last_frame_ns: AtomicU64,
    /// From the start of the last frame until the graphics card finished it or, when that is unknown, until Present.
    pub latency_us: AtomicU32,
    /// The time set aside for each frame, from the end of the wait until it has to be ready.
    pub reserve_us: AtomicU32,
    /// The time between two frames leaving the game.
    pub intervals_us: [AtomicU32; INTERVALS],
}

pub fn mapping_name(process_id: u32) -> String {
    format!("Local\\FrameTempoEngine_{process_id}")
}
