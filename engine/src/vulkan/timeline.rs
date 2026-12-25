//! Follows a Vulkan game's frames on the graphics card, with nothing but fences: the engine arrives after the game created
//! its device, too late to know the queue families that timestamps need or to turn on an extension.

use super::abi::*;
use crate::clock::now;
use crate::gpu::Timeline;
use std::cell::Cell;
use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};

const FRAMES_IN_FLIGHT: usize = 8;

thread_local! {
    /// The queue in the hands of this thread's vkQueuePresentKHR, the only one it may send work to.
    pub static PRESENTING: Cell<Handle> = const { Cell::new(null_mut()) };
}

/// The presenting queue while the first work of the next frame has not reached it, and when it did.
static AWAITED_QUEUE: AtomicUsize = AtomicUsize::new(0);
static FIRST_WORK: AtomicI64 = AtomicI64::new(0);

/// Called for all the work the game sends to a queue.
pub fn note_work(queue: Handle) {
    if AWAITED_QUEUE.load(Ordering::Relaxed) == queue as usize && AWAITED_QUEUE.swap(0, Ordering::Relaxed) != 0 {
        FIRST_WORK.store(now(), Ordering::Release);
    }
}

/// The driver's functions, without our hooks.
#[derive(Clone, Copy)]
pub struct Functions {
    pub submit: QueueSubmit,
    pub create_fence: CreateFence,
    pub destroy_fence: DestroyFence,
    pub reset_fences: ResetFences,
    pub wait_for_fences: WaitForFences,
}

struct Followed {
    device: usize,
    fences: [Object; FRAMES_IN_FLIGHT],
    /// Which fences the card or the thread still has.
    is_busy: [AtomicBool; FRAMES_IN_FLIGHT],
    is_stopping: AtomicBool,
    finished: Mutex<Vec<(u64, i64)>>,
}

pub struct VulkanTimeline {
    functions: Functions,
    followed: Arc<Followed>,
    /// Empty once the timeline is being dropped, which ends the thread.
    sent: Option<Sender<(u64, usize)>>,
    /// Says, when the thread ends, whether the card let go of every fence.
    ended: Receiver<bool>,
    /// When the first work of each frame reached the card, and when each frame ended, until both are known.
    starts: VecDeque<(u64, i64)>,
    ends: VecDeque<(u64, i64)>,
    finished: VecDeque<(u64, i64)>,
}

impl VulkanTimeline {
    pub fn new(device: Handle, functions: Functions) -> Option<Self> {
        let mut fences = [0; FRAMES_IN_FLIGHT];
        let info = FenceCreateInfo { kind: FENCE_CREATE_INFO, next: null(), flags: 0 };
        // SAFETY: the game is presenting with this device, so it is alive.
        let is_created = fences.iter_mut().all(|fence| unsafe { (functions.create_fence)(device, &info, null(), fence) } == SUCCESS);
        let followed = Arc::new(Followed { device: device as usize, fences, is_busy: Default::default(), is_stopping: AtomicBool::new(false), finished: Mutex::default() });
        let (sent, received) = channel();
        let (end, ended) = channel();
        let theirs = Arc::clone(&followed);
        let watch = move || {
            let _ = end.send(watch(&theirs, &functions, &received));
        };
        if !is_created || std::thread::Builder::new().name("FrameTempo".into()).spawn(watch).is_err() {
            destroy_fences(&followed, &functions);
            return None;
        }
        Some(Self { functions, followed, sent: Some(sent), ended, starts: VecDeque::new(), ends: VecDeque::new(), finished: VecDeque::new() })
    }

    fn collect(&mut self) {
        const LARGEST_BACKLOG: usize = 64;
        if let Ok(mut finished) = self.followed.finished.lock() {
            self.ends.extend(finished.iter());
            self.finished.extend(finished.drain(..));
        }
        self.ends.drain(..self.ends.len().saturating_sub(LARGEST_BACKLOG));
        self.starts.drain(..self.starts.len().saturating_sub(LARGEST_BACKLOG));
    }
}

impl Timeline for VulkanTimeline {
    fn begin(&mut self, _: u64) {
        FIRST_WORK.store(0, Ordering::Relaxed);
        AWAITED_QUEUE.store(PRESENTING.get() as usize, Ordering::Release);
    }

    fn end(&mut self, frame: u64) -> bool {
        AWAITED_QUEUE.store(0, Ordering::Relaxed);
        let first_work = FIRST_WORK.swap(0, Ordering::Acquire);
        let slot = frame as usize % FRAMES_IN_FLIGHT;
        let followed = &self.followed;
        if followed.is_busy[slot].load(Ordering::Acquire) {
            return false;
        }
        // SAFETY: neither the card nor the thread has the fence, and the queue belongs to this thread until Present returns.
        // An empty submission signals the fence when all the work sent to the queue before it is done.
        let is_sent = unsafe {
            (self.functions.reset_fences)(followed.device as Handle, 1, &followed.fences[slot]) == SUCCESS
                && (self.functions.submit)(PRESENTING.get(), 0, null(), followed.fences[slot]) == SUCCESS
        };
        if !is_sent {
            return false;
        }
        followed.is_busy[slot].store(true, Ordering::Release);
        if first_work != 0 {
            self.starts.push_back((frame, first_work));
        }
        self.sent.as_ref().is_some_and(|sent| sent.send((frame, slot)).is_ok())
    }

    fn finished(&mut self) -> VecDeque<(u64, i64)> {
        self.collect();
        std::mem::take(&mut self.finished)
    }

    /// From the end of a frame until the first work of the next one reached the queue.
    fn idle_ns(&mut self) -> Option<i64> {
        self.collect();
        while let (Some(&(frame, start)), Some(&(ended, end))) = (self.starts.front(), self.ends.front()) {
            if ended + 1 < frame {
                self.ends.pop_front();
                continue;
            }
            self.starts.pop_front();
            if ended + 1 == frame {
                return Some((start - end).max(0));
            }
        }
        None
    }
}

impl Drop for VulkanTimeline {
    fn drop(&mut self) {
        /// The thread looks up more often than this.
        const LONGEST_END: Duration = Duration::from_secs(1);
        AWAITED_QUEUE.store(0, Ordering::Relaxed);
        self.followed.is_stopping.store(true, Ordering::Release);
        self.sent = None;
        // Fences the card still has are left to the end of the device.
        if self.ended.recv_timeout(LONGEST_END) == Ok(true) {
            destroy_fences(&self.followed, &self.functions);
        }
    }
}

/// Only for fences nobody uses any more.
fn destroy_fences(followed: &Followed, functions: &Functions) {
    for &fence in &followed.fences {
        // SAFETY: a timeline ends before its device, and destroying a fence that was never created does nothing.
        unsafe { (functions.destroy_fence)(followed.device as Handle, fence, null()) };
    }
}

/// Notes when each frame ends. A thread does it because the game's own is working on the next frame by then.
/// Returns whether every fence it was sent is free.
fn watch(followed: &Followed, functions: &Functions, sent: &Receiver<(u64, usize)>) -> bool {
    const LOOK_UP_NS: u64 = 100_000_000;
    // SAFETY: only the current thread is changed.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }
    for (frame, slot) in sent {
        let result = loop {
            // SAFETY: the device and its fences live until this thread ends.
            let result = unsafe { (functions.wait_for_fences)(followed.device as Handle, 1, &followed.fences[slot], 1, LOOK_UP_NS) };
            if result != TIMEOUT || followed.is_stopping.load(Ordering::Acquire) {
                break result;
            }
        };
        let time = now();
        if result != SUCCESS {
            // The device was lost, or the engine is leaving before the card is done.
            return false;
        }
        followed.is_busy[slot].store(false, Ordering::Release);
        if let Ok(mut finished) = followed.finished.lock() {
            finished.push((frame, time));
        }
    }
    true
}
