//! Follows a Direct3D 11 game's frames on the graphics card.

use crate::clock::now;
use crate::gpu::{Fence, Timeline, Watcher};
use std::collections::VecDeque;
use windows::Win32::Graphics::Direct3D11::*;
use windows::core::Interface;

struct FrameFence(ID3D11Fence);
// SAFETY: a fence is free-threaded.
unsafe impl Send for FrameFence {}
impl Fence for FrameFence {
    fn completed(&self) -> u64 {
        // SAFETY: only reads the fence.
        unsafe { self.0.GetCompletedValue() }
    }
}

/// The time on the graphics card's clock when it reached the start and the end of a frame's work.
struct Marks {
    /// The frames the marks were last placed for.
    begun: u64,
    ended: u64,
    /// When the game had sent all of it.
    sent: i64,
    begin: ID3D11Query,
    end: ID3D11Query,
}

const FRAMES_IN_FLIGHT: usize = 8;

pub struct D3D11Timeline {
    context: ID3D11DeviceContext4,
    fence: ID3D11Fence,
    watcher: Watcher,
    frame: u64,
    marks: Vec<Marks>,
    ns_per_tick: Option<f64>,
    disjoint: ID3D11Query,
    /// The next frame whose marks were not read yet, and where the one before it ended.
    unread: u64,
    last_end: Option<u64>,
    /// When the last frames finished, by the processor's clock, and those `finished` still has to return.
    finished_at: [(u64, i64); FRAMES_IN_FLIGHT],
    finished: VecDeque<(u64, i64)>,
}

// SAFETY: used by one thread at a time, the one that presents, which is the one allowed to use the immediate context.
unsafe impl Send for D3D11Timeline {}

impl D3D11Timeline {
    pub fn new(device: &ID3D11Device) -> Option<Self> {
        let query = |kind| {
            let mut query = None;
            // SAFETY: the description lives during the call.
            unsafe { device.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut query)) }.ok()?;
            query
        };
        // SAFETY: plain creation calls on a live device.
        unsafe {
            let context: ID3D11DeviceContext4 = device.GetImmediateContext().ok()?.cast().ok()?;
            let mut fence: Option<ID3D11Fence> = None;
            device.cast::<ID3D11Device5>().ok()?.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence).ok()?;
            let fence = fence?;
            let watcher = Watcher::new(FrameFence(fence.clone()))?;
            let marks = (0..FRAMES_IN_FLIGHT).map(|_| Some(Marks { begun: 0, ended: 0, sent: 0, begin: query(D3D11_QUERY_TIMESTAMP)?, end: query(D3D11_QUERY_TIMESTAMP)? })).collect::<Option<Vec<_>>>()?;
            let disjoint = query(D3D11_QUERY_TIMESTAMP_DISJOINT)?;
            // Only to learn the frequency of the card's clock.
            context.Begin(&disjoint);
            context.End(&disjoint);
            Some(Self { context, fence, watcher, frame: 0, marks, ns_per_tick: None, disjoint, unread: 1, last_end: None, finished_at: Default::default(), finished: VecDeque::new() })
        }
    }

    fn collect(&mut self) {
        for finished in self.watcher.take() {
            self.finished_at[finished.0 as usize % FRAMES_IN_FLIGHT] = finished;
            self.finished.push_back(finished);
        }
    }

    fn read<T: Default>(&self, query: &ID3D11Query) -> Option<T> {
        let mut value = T::default();
        // SAFETY: `value` has the type the query writes. S_FALSE, "not ready", is told apart by the raw call below.
        let ready = unsafe {
            (Interface::vtable(&self.context).base__.base__.base__.base__.GetData)(
                Interface::as_raw(&self.context), Interface::as_raw(query), (&raw mut value).cast(), size_of::<T>() as u32, D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32)
        };
        (ready.0 == 0).then_some(value)
    }
}

impl Timeline for D3D11Timeline {
    fn begin(&mut self, frame: u64) {
        let marks = &mut self.marks[frame as usize % FRAMES_IN_FLIGHT];
        marks.begun = frame;
        // SAFETY: called by the presenting thread.
        unsafe { self.context.End(&marks.begin) };
    }

    fn end(&mut self, frame: u64) -> bool {
        self.frame = frame;
        let sent = now();
        let marks = &mut self.marks[frame as usize % FRAMES_IN_FLIGHT];
        (marks.ended, marks.sent) = (frame, sent);
        // SAFETY: as in `begin`; the event lives as long as the watcher.
        unsafe {
            self.context.End(&marks.end);
            let is_followed = self.context.Signal(&self.fence, frame).is_ok() && self.fence.SetEventOnCompletion(frame, self.watcher.event()).is_ok();
            self.context.Flush();
            is_followed
        }
    }

    fn finished(&mut self) -> VecDeque<(u64, i64)> {
        self.collect();
        std::mem::take(&mut self.finished)
    }

    /// The card also stops between frames to draw the desktop, so the frame counts as late only from the end of the one before
    /// until the game sent it.
    fn idle_ns(&mut self) -> Option<i64> {
        self.collect();
        let ns_per_tick = match self.ns_per_tick {
            Some(ns) => ns,
            None => {
                let clock: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = self.read(&self.disjoint)?;
                *self.ns_per_tick.insert(1e9 / clock.Frequency.max(1) as f64)
            }
        };
        while self.unread <= self.frame {
            let marks = &self.marks[self.unread as usize % FRAMES_IN_FLIGHT];
            if marks.begun != self.unread || marks.ended != self.unread {
                // A skipped frame, or one so old that its marks were reused.
                (self.unread, self.last_end) = (self.unread.max(self.frame.saturating_sub(FRAMES_IN_FLIGHT as u64)) + 1, None);
                continue;
            }
            let end: u64 = self.read(&marks.end)?;
            let begin: u64 = self.read(&marks.begin)?;
            let (sent, before) = (marks.sent, self.unread - 1);
            let (known, finished) = self.finished_at[before as usize % FRAMES_IN_FLIGHT];
            self.unread += 1;
            if let Some(last_end) = self.last_end.replace(end) {
                let stopped = (begin.saturating_sub(last_end) as f64 * ns_per_tick) as i64;
                let late = if known == before { (sent - finished).max(0) } else { 0 };
                return Some(stopped.min(late));
            }
        }
        None
    }
}
