//! Reads the RTSS shared memory (RTSSSharedMemory.h in the SDK, format v2.5 onwards).

use crate::win::{from_ansi, wide};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Memory::{FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery};
use windows_sys::Win32::System::SystemInformation::GetTickCount;

const SIGNATURE: u32 = 0x5254_5353; // 'RTSS'
const MINIMUM_VERSION: u32 = 0x0002_0005;
/// Before it RTSS does not publish the game's work time.
const WORK_VERSION: u32 = 0x0002_0015;
const NAME: usize = 4;
const NAME_LENGTH: usize = 260;
const TIME0: usize = 268;
const TIME1: usize = 272;
const FRAMES: usize = 276;
const FRAMETIMES: usize = 924;
const FRAMETIME_COUNT: usize = 1024;
const FRAMETIME_POSITION: usize = 5020;
/// Frames summed up in each bar on screen. Divides `FRAMETIME_COUNT`, so the bars move without changing value.
const BLOCK: usize = 16;
const SIMULATION_START: usize = 0x2418;
const PRESENT_START: usize = 0x2438;
const GPU_START: usize = 0x2468;
const GPU_END: usize = 0x2470;
const GPU_ACTIVE: usize = 0x2478;
const GPU_FRAME: usize = 0x247C;
/// How much of a long frame counts in an average, in frames: an isolated hitch says nothing about whether the game holds its limit.
const LONGEST_COUNTED: f64 = 1.5;
const STALE_AFTER_MS: i32 = 2500;

pub struct LiveGame {
    pub path: String,
    pub executable: String,
    pub process_id: u32,
    pub fps: f64,
    /// How the last frame went; `None` when the driver does not report it.
    pub frame: Option<FrameTimes>,
    /// The slowest frame of each group of `BLOCK` frames, oldest to newest, in milliseconds.
    pub slowest_ms: Vec<f64>,
    entry: usize,
}

/// One frame, in milliseconds.
#[derive(Clone, Copy)]
pub struct FrameTimes {
    /// Identifies the frame.
    start: u64,
    /// The game's own work, up to Present, without the limiter's wait.
    cpu_ms: f64,
    /// How long the graphics card worked on it.
    gpu_ms: f64,
    /// From the start of the frame until the graphics card finished it: within 0.2 ms of reaching the screen.
    pub latency_ms: f64,
    /// How long it waited for the graphics card to finish the frames before it.
    queue_ms: f64,
    /// The time between the ends of the last two frames on the graphics card.
    interval_ms: f64,
}

impl FrameTimes {
    /// The time the frame needs from start to end. The card usually gets the bulk of the work at Present, so the two add up;
    /// in a game that overlaps them this asks for more than it needs, which costs latency but never pace.
    pub fn work_ms(&self) -> f64 {
        self.cpu_ms + self.gpu_ms
    }

    /// Whether whole frames pile up in front of the graphics card, each one adding its time to the latency.
    pub fn is_queued(&self) -> bool {
        self.queue_ms > self.interval_ms && self.gpu_ms > 0.8 * self.interval_ms
    }
}

/// The mapping only exists while RTSS is open, and a reopened RTSS creates another: callers reopen it when they see no games.
pub struct SharedMemory {
    base: *const u8,
    len: usize,
}

impl SharedMemory {
    pub fn open() -> Option<Self> {
        // SAFETY: read-only; the name ends in zero, and `VirtualQuery` gives the real size of the mapped region.
        // The region stays valid after the handle is closed.
        unsafe {
            let mapping = OpenFileMappingW(FILE_MAP_READ, 0, wide("RTSSSharedMemoryV2").as_ptr());
            if mapping.is_null() {
                return None;
            }
            let base = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0).Value.cast::<u8>().cast_const();
            CloseHandle(mapping);
            if base.is_null() {
                return None;
            }
            let mut region: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery(base.cast(), &mut region, size_of::<MEMORY_BASIC_INFORMATION>());
            Some(Self { base, len: region.RegionSize })
        }
    }

    /// The 3D programs that presented frames recently.
    pub fn games(&self) -> Vec<LiveGame> {
        if self.u32(0) != SIGNATURE || self.u32(4) < MINIMUM_VERSION {
            return Vec::new();
        }
        let (size, first, count) = (self.u32(8) as usize, self.u32(12) as usize, self.u32(16) as usize);
        (0..count).filter_map(|i| self.game(first + i * size)).collect()
    }

    fn game(&self, entry: usize) -> Option<LiveGame> {
        let process_id = self.u32(entry);
        if process_id == 0 {
            return None;
        }
        let (start, end) = (self.u32(entry + TIME0), self.u32(entry + TIME1));
        let elapsed = end.wrapping_sub(start);
        // SAFETY: only reads the system clock.
        let age = unsafe { GetTickCount() }.wrapping_sub(end) as i32;
        if start == 0 || elapsed == 0 || age > STALE_AFTER_MS {
            return None;
        }

        let path: Vec<u8> = (0..NAME_LENGTH).map(|i| self.read(entry + NAME + i)).collect();
        let path = from_ansi(&path);
        Some(LiveGame {
            executable: path.rsplit('\\').next().unwrap_or_default().to_owned(),
            path,
            slowest_ms: self.slowest_frames(entry),
            process_id,
            fps: 1000.0 * f64::from(self.u32(entry + FRAMES)) / f64::from(elapsed),
            frame: self.frame(entry),
            entry,
        })
    }

    /// The group still being written mixes new and old frames, so it is left out.
    fn slowest_frames(&self, entry: usize) -> Vec<f64> {
        const BLOCKS: usize = FRAMETIME_COUNT / BLOCK;
        let current = self.u32(entry + FRAMETIME_POSITION) as usize % FRAMETIME_COUNT / BLOCK;
        (1..BLOCKS)
            .map(|i| (current + i) % BLOCKS * BLOCK)
            .filter_map(|first| (first..first + BLOCK).map(|frame| self.u32(entry + FRAMETIMES + 4 * frame)).max())
            .filter(|&microseconds| microseconds != 0)
            .map(|microseconds| f64::from(microseconds) / 1000.0)
            .collect()
    }

    /// RTSS gets these markers from the NVIDIA driver; on other cards the fields stay zero.
    fn frame(&self, entry: usize) -> Option<FrameTimes> {
        if self.u32(4) < WORK_VERSION {
            return None;
        }
        let [start, present, gpu_start, gpu_end] = [SIMULATION_START, PRESENT_START, GPU_START, GPU_END].map(|field| self.read::<u64>(entry + field));
        let [gpu_active, interval] = [GPU_ACTIVE, GPU_FRAME].map(|field| f64::from(self.u32(entry + field)) / 1000.0);
        // The game writes while we read: a start that changed midway mixes two frames.
        let is_torn = start != self.read::<u64>(entry + SIMULATION_START);
        let ms = |from: u64, to: u64| to.saturating_sub(from) as f64 / 1000.0;
        (!is_torn && start != 0 && present > start && gpu_end > start).then(|| FrameTimes {
            start,
            cpu_ms: ms(start, present),
            gpu_ms: gpu_active,
            latency_ms: ms(start, gpu_end),
            queue_ms: ms(present, gpu_start),
            interval_ms: interval,
        })
    }

    fn u32(&self, offset: usize) -> u32 {
        self.read(offset)
    }

    /// Outside the mapping it returns zero, which readers already treat as an empty field.
    fn read<T: Copy + Default>(&self, offset: usize) -> T {
        if offset + size_of::<T>() > self.len {
            return T::default();
        }
        // SAFETY: the range is inside the mapped region, which lives as long as `self`, and T is an integer.
        // Volatile because RTSS writes at the same time.
        unsafe { self.base.add(offset).cast::<T>().read_volatile() }
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        // SAFETY: `base` came from `MapViewOfFile` and nobody keeps pointers into the region.
        unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.base.cast_mut().cast() }) };
    }
}

/// Follows a game and hands over each frame only once.
pub struct WorkProbe {
    entry: usize,
    process_id: u32,
    last_start: u64,
}

impl WorkProbe {
    pub fn new(game: &LiveGame) -> Self {
        Self { entry: game.entry, process_id: game.process_id, last_start: 0 }
    }

    /// The share of the last `seconds` of frames that took more than `ratio` times the expected time. Works on any card.
    pub fn late_share(&self, memory: &SharedMemory, target_ms: f64, seconds: f64, ratio: f64) -> Option<f64> {
        if memory.u32(self.entry) != self.process_id {
            return None;
        }
        let count = ((seconds * 1000.0 / target_ms) as usize).clamp(1, FRAMETIME_COUNT);
        let next = memory.u32(self.entry + FRAMETIME_POSITION) as usize % FRAMETIME_COUNT;
        let late = (1..=count)
            .map(|age| memory.u32(self.entry + FRAMETIMES + 4 * ((next + FRAMETIME_COUNT - age) % FRAMETIME_COUNT)))
            .filter(|&microseconds| f64::from(microseconds) / 1000.0 > target_ms * ratio)
            .count();
        Some(late as f64 / count as f64)
    }

    /// The average time between the last `seconds` of frames.
    pub fn average_ms(&self, memory: &SharedMemory, target_ms: f64, seconds: f64) -> f64 {
        let count = ((seconds * 1000.0 / target_ms) as usize).clamp(1, FRAMETIME_COUNT);
        let next = memory.u32(self.entry + FRAMETIME_POSITION) as usize % FRAMETIME_COUNT;
        let total: f64 = (1..=count)
            .map(|age| memory.u32(self.entry + FRAMETIMES + 4 * ((next + FRAMETIME_COUNT - age) % FRAMETIME_COUNT)))
            .map(|microseconds| (f64::from(microseconds) / 1000.0).min(target_ms * LONGEST_COUNTED))
            .sum();
        total / count as f64
    }

    /// `None` while there is no new frame.
    pub fn new_frame(&mut self, memory: &SharedMemory) -> Option<FrameTimes> {
        let frame = memory.frame(self.entry)?;
        if frame.start == self.last_start || memory.u32(self.entry) != self.process_id {
            return None;
        }
        self.last_start = frame.start;
        Some(frame)
    }
}
