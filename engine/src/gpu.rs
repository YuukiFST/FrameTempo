//! When the graphics card finishes each frame, whatever the graphics API.

use crate::clock::now;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, INFINITE, SetEvent, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL, WaitForSingleObject};

/// The frames of one swap chain on the graphics card. The caller numbers them from 1, in order, and may skip some.
pub trait Timeline: Send {
    /// Right after Present: the next work the card receives belongs to `frame`.
    fn begin(&mut self, frame: u64);
    /// Right before Present: `frame` has all its work. Sends it to the card and returns whether it will be followed.
    fn end(&mut self, frame: u64) -> bool;
    /// The frames finished since the last call: the number of the newest and when it finished.
    fn finished(&mut self) -> VecDeque<(u64, i64)>;
    /// How long the card stood still waiting for the game between two frames, for a recent frame. Close to 0 while there is a queue.
    fn idle_ns(&mut self) -> Option<i64>;
}

/// A counter on the graphics card that signals an event when it passes a value.
pub trait Fence: Send + 'static {
    fn completed(&self) -> u64;
}

struct EventHandle(HANDLE);
// SAFETY: an event handle can be used from any thread.
unsafe impl Send for EventHandle {}
unsafe impl Sync for EventHandle {}
impl Drop for EventHandle {
    fn drop(&mut self) {
        // SAFETY: created by `Watcher::new`, and the last owner is letting go of it.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Watched {
    event: EventHandle,
    is_stopping: AtomicBool,
    finished: Mutex<VecDeque<(u64, i64)>>,
}

/// Notes the time each fence value is reached. A thread does it because the game's own is working on the next frame by then.
pub struct Watcher(Arc<Watched>);

impl Watcher {
    pub fn new(fence: impl Fence) -> Option<Self> {
        // SAFETY: an unnamed event with default security, reset by each wait.
        let event = EventHandle(unsafe { CreateEventW(None, false, false, None) }.ok()?);
        let watched = Arc::new(Watched { event, is_stopping: AtomicBool::new(false), finished: Mutex::default() });
        let theirs = Arc::clone(&watched);
        std::thread::Builder::new().name("FrameTempo".into()).spawn(move || watch(&theirs, &fence)).ok()?;
        Some(Self(watched))
    }

    pub fn event(&self) -> HANDLE {
        self.0.event.0
    }

    pub fn take(&self) -> VecDeque<(u64, i64)> {
        self.0.finished.lock().map(|mut finished| std::mem::take(&mut *finished)).unwrap_or_default()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.is_stopping.store(true, Ordering::Release);
        // SAFETY: the event lives as long as `self.0`.
        unsafe {
            let _ = SetEvent(self.0.event.0);
        }
    }
}

fn watch(watched: &Watched, fence: &impl Fence) {
    const LARGEST_BACKLOG: usize = 64;
    let mut last = 0;
    // SAFETY: only the current thread is changed, and the event lives as long as `watched`.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        loop {
            WaitForSingleObject(watched.event.0, INFINITE);
            let time = now();
            if watched.is_stopping.load(Ordering::Acquire) {
                return;
            }
            let completed = fence.completed();
            // A lost device reports the largest value of all.
            if completed <= last || completed == u64::MAX {
                continue;
            }
            last = completed;
            if let Ok(mut finished) = watched.finished.lock() {
                if finished.len() == LARGEST_BACKLOG {
                    finished.pop_front();
                }
                finished.push_back((completed, time));
            }
        }
    }
}
