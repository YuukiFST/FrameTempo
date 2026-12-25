//! Follows a Direct3D 12 game's frames on the graphics card.
//!
//! The card gets nothing but a signal after each frame. How long it stood still comes from the processor's clock: from the end of
//! a frame until the game sent the first work of the next one. Command lists of ours would tell it from the card's own clock, but
//! sending them costs the game several times more than the signal.

mod queue;

use crate::gpu::{Fence, Timeline, Watcher};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;
use windows::core::Interface;

const FRAMES_IN_FLIGHT: usize = 8;
/// What the fences of a lost device report.
const LOST: u64 = u64::MAX;

/// What the game's thread and the watcher's share: empty when no queue is being followed.
type Shared = Mutex<Option<Followed>>;

struct FrameFence {
    fence: ID3D12Fence,
    /// The last value the card was asked to signal.
    signaled: Arc<AtomicU64>,
    shared: Weak<Shared>,
}
// SAFETY: a fence is free-threaded.
unsafe impl Send for FrameFence {}
impl Fence for FrameFence {
    fn completed(&self) -> u64 {
        // SAFETY: only reads the fence.
        let completed = unsafe { self.fence.GetCompletedValue() };
        // There is one device for each card, so the game can only create a new one after everybody lets go of the lost one.
        if completed == LOST
            && let Some(shared) = self.shared.upgrade()
            && let Ok(mut followed) = shared.lock()
        {
            *followed = None;
        }
        completed
    }
}

impl Drop for FrameFence {
    /// The card may still have to signal the fence. The watcher's thread can wait for it without holding the game.
    fn drop(&mut self) {
        const LONGEST_WAIT: Duration = Duration::from_secs(10);
        let started = Instant::now();
        // SAFETY: only reads the fence.
        while unsafe { self.fence.GetCompletedValue() } < self.signaled.load(Ordering::Acquire) {
            if started.elapsed() > LONGEST_WAIT {
                // A stuck card: losing a fence is better than taking it away from under it.
                std::mem::forget(self.fence.clone());
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The frames of one queue.
struct Followed {
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    signaled: Arc<AtomicU64>,
    watcher: Watcher,
    is_hooked: bool,
    /// The frame whose first work is being waited for, or already came.
    expected: u64,
    /// When the first work of each recent frame was sent.
    sent: [(u64, i64); FRAMES_IN_FLIGHT],
    /// The finished frames that `idle_ns` still has to look at, those that `finished` still has to return, and the last one.
    unread: VecDeque<(u64, i64)>,
    read: VecDeque<(u64, i64)>,
    last: (u64, i64),
}

impl Followed {
    fn new(queue: ID3D12CommandQueue, shared: Weak<Shared>) -> Option<Self> {
        // SAFETY: calls on live objects; the event lives as long as the watcher.
        unsafe {
            let mut device: Option<ID3D12Device> = None;
            queue.GetDevice(&mut device).ok()?;
            let fence: ID3D12Fence = device?.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?;
            let signaled = Arc::<AtomicU64>::default();
            let watcher = Watcher::new(FrameFence { fence: fence.clone(), signaled: Arc::clone(&signaled), shared })?;
            // Wakes the watcher when the device is lost, even while no frame is being followed.
            fence.SetEventOnCompletion(LOST, watcher.event()).ok()?;
            let is_hooked = queue::hook(&queue);
            Some(Self { queue, fence, signaled, watcher, is_hooked, expected: 0, sent: Default::default(), unread: VecDeque::new(), read: VecDeque::new(), last: (0, 0) })
        }
    }

    fn expect(&mut self, frame: u64, ignores_this_thread: bool) {
        if self.is_hooked {
            queue::expect(&self.queue, ignores_this_thread);
            self.expected = frame;
        }
    }

    fn begin(&mut self, frame: u64) {
        if self.expected == frame {
            queue::accept_every_thread();
        } else {
            self.expect(frame, false);
        }
    }

    fn end(&mut self, frame: u64) -> bool {
        if let Some(sent) = queue::take_sent().filter(|_| self.expected == frame) {
            self.sent[frame as usize % FRAMES_IN_FLIGHT] = (frame, sent);
        }
        // SAFETY: calls on live objects; the event lives as long as the watcher.
        let is_followed = unsafe { self.fence.SetEventOnCompletion(frame, self.watcher.event()).is_ok() && self.queue.Signal(&self.fence, frame).is_ok() };
        if is_followed {
            self.signaled.store(frame, Ordering::Release);
        }
        // Other threads of the game may already send the next frame while this one waits for its turn.
        self.expect(frame + 1, true);
        is_followed
    }

    fn finished(&mut self) -> VecDeque<(u64, i64)> {
        std::mem::take(&mut self.read)
    }

    fn idle_ns(&mut self) -> Option<i64> {
        if self.unread.is_empty() {
            self.unread = self.watcher.take();
        }
        while let Some(finished) = self.unread.pop_front() {
            self.read.push_back(finished);
            let before = std::mem::replace(&mut self.last, finished);
            let (frame, sent) = self.sent[finished.0 as usize % FRAMES_IN_FLIGHT];
            if frame == finished.0 && before.0 + 1 == frame {
                return Some((sent - before.1).max(0));
            }
        }
        None
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        queue::take_sent();
    }
}

// SAFETY: the objects are free-threaded.
unsafe impl Send for Followed {}

pub struct D3D12Timeline {
    /// Only an address, so as not to keep the swap chain alive. Read during its Present alone.
    swap_chain: *mut c_void,
    queue_address: Option<usize>,
    shared: Arc<Shared>,
}

// SAFETY: the address is only used by the thread that presents.
unsafe impl Send for D3D12Timeline {}

impl D3D12Timeline {
    /// The queue may take a few frames to be found. Until then no frame is followed.
    pub fn new(swap_chain: &IDXGISwapChain) -> Option<Self> {
        queue::learn(swap_chain).ok()?;
        Some(Self { swap_chain: swap_chain.as_raw(), queue_address: None, shared: Arc::default() })
    }

    /// Follows the queue the swap chain has now, if it can be told.
    fn attach(&mut self, address: Option<usize>) {
        // The old one goes first: only one can be waiting for work.
        self.with(|followed| *followed = None);
        self.queue_address = address;
        // SAFETY: called during Present of this swap chain.
        let swap_chain = unsafe { IDXGISwapChain::from_raw_borrowed(&self.swap_chain) };
        let followed = swap_chain.and_then(queue::find).and_then(|queue| Followed::new(queue, Arc::downgrade(&self.shared)));
        self.with(|shared| *shared = followed);
    }

    fn with<T: Default>(&self, action: impl FnOnce(&mut Option<Followed>) -> T) -> T {
        self.shared.lock().map(|mut followed| action(&mut followed)).unwrap_or_default()
    }
}

impl Timeline for D3D12Timeline {
    fn begin(&mut self, frame: u64) {
        self.with(|followed| {
            if let Some(followed) = followed {
                followed.begin(frame);
            }
        });
    }

    fn end(&mut self, frame: u64) -> bool {
        // SAFETY: the game is presenting this swap chain.
        let address = unsafe { queue::address(self.swap_chain) };
        if address != self.queue_address {
            self.attach(address);
        }
        self.with(|followed| followed.as_mut().is_some_and(|followed| followed.end(frame)))
    }

    fn finished(&mut self) -> VecDeque<(u64, i64)> {
        self.with(|followed| followed.as_mut().map(Followed::finished).unwrap_or_default())
    }

    fn idle_ns(&mut self) -> Option<i64> {
        self.with(|followed| followed.as_mut()?.idle_ns())
    }
}
