//! Puts the pacer around the calls that send a frame to the screen, whatever the graphics API.

use crate::clock::{MS, now};
use crate::gpu::Timeline;
use crate::pacer::Pacer;
use crate::{publish, wanted_period};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static PACED: Mutex<Option<Paced>> = Mutex::new(None);
/// Set when the engine failed inside this game: from then on it only passes calls along.
static IS_BROKEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Api {
    D3D11 = 1,
    D3D12 = 2,
    Vulkan = 3,
    /// Presents through DXGI, but the engine cannot follow its graphics card.
    Other = 4,
}

/// The swap chain being limited. A game can have others, such as a launcher's or a tool window's.
struct Paced {
    swap_chain: usize,
    api: Api,
    pacer: Pacer,
    last_present: i64,
}

/// Presents a frame of `swap_chain` with `original`, waiting before and after it. `follow` finds the graphics card behind a
/// swap chain that is going to be limited for the first time.
pub fn pace<T>(swap_chain: usize, follow: impl FnOnce() -> (Api, Option<Box<dyn Timeline>>), original: impl Fn() -> T) -> T {
    if IS_BROKEN.load(Ordering::Relaxed) {
        return original();
    }
    // Taken only when one Present happens inside another or two swap chains present at once.
    let Ok(mut paced) = PACED.try_lock() else { return original() };
    let period = wanted_period();
    if !guarded(|| before(&mut paced, swap_chain, follow, period)) {
        return original();
    }
    let result = original();
    guarded(|| {
        if let Some(paced) = &mut *paced {
            publish(paced.api, &paced.pacer.after_present(period));
        }
        true
    });
    result
}

/// A failure of ours must not take the game with it.
fn guarded(step: impl FnOnce() -> bool) -> bool {
    catch_unwind(AssertUnwindSafe(step)).unwrap_or_else(|_| {
        IS_BROKEN.store(true, Ordering::Relaxed);
        false
    })
}

/// Returns whether this is the swap chain being limited.
fn before(paced: &mut Option<Paced>, swap_chain: usize, follow: impl FnOnce() -> (Api, Option<Box<dyn Timeline>>), period: i64) -> bool {
    /// How long the limited swap chain can go without a frame before another takes its place.
    const ABANDONED: i64 = 500 * MS;
    let time = now();
    if paced.as_ref().is_none_or(|paced| time - paced.last_present > ABANDONED) {
        let (api, timeline) = follow();
        match paced {
            // After such a pause the address can belong to a new swap chain, on another device.
            Some(paced) if paced.swap_chain == swap_chain => {
                paced.api = api;
                paced.pacer.follow(timeline);
            }
            _ => *paced = Some(Paced { swap_chain, api, pacer: Pacer::new(timeline), last_present: time }),
        }
    }
    let Some(paced) = paced.as_mut().filter(|paced| paced.swap_chain == swap_chain) else { return false };
    paced.last_present = time;
    paced.pacer.before_present(period);
    true
}
