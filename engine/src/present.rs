//! Puts the pacer around the calls that send a frame to the screen, whatever the graphics API.

use crate::clock::{MS, now};
use crate::gpu::Timeline;
use crate::pacer::Pacer;
use crate::{publish, vulkan, wanted_period};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static PACED: Mutex<Option<Paced>> = Mutex::new(None);
/// Set when the engine failed inside this game: from then on it only passes calls along.
static IS_BROKEN: AtomicBool = AtomicBool::new(false);
/// Whether the limited swap chain is a Vulkan one, and whether it is the Direct3D one a Vulkan driver presents with.
static IS_VULKAN: AtomicBool = AtomicBool::new(false);
static IS_DRIVERS: AtomicBool = AtomicBool::new(false);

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
        // The limited one may be about to present on another thread.
        drop(paced);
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

/// Gives the pace of `old` to `new`, the swap chain that takes its place.
pub fn rename(old: usize, new: usize) {
    change_vulkan(|paced| {
        if let Some(paced) = paced.as_mut().filter(|paced| paced.swap_chain == old) {
            paced.swap_chain = new;
        }
    });
}

/// Releases everything of the limited swap chain if `is_gone` recognizes it.
pub fn forget(is_gone: impl Fn(usize) -> bool) {
    change_vulkan(|paced| drop(paced.take_if(|paced| is_gone(paced.swap_chain))));
}

/// Waits for a Present that is under way, which is only safe with Vulkan: a Direct3D one can be waiting for this very
/// thread when Direct3D runs on top of Vulkan, as in DXVK.
fn change_vulkan(change: impl FnOnce(&mut Option<Paced>)) {
    if IS_VULKAN.load(Ordering::Acquire) {
        guarded(|| {
            change(&mut PACED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
            true
        });
    }
}

/// Releases everything of the limited Direct3D swap chain if `is_gone` recognizes it, and returns whether it did. Leaves alone one
/// that is presenting right now, perhaps on this very thread.
pub fn let_go(is_gone: impl Fn(usize) -> bool) -> bool {
    guarded(|| {
        PACED.try_lock().is_ok_and(|mut paced| !IS_VULKAN.load(Ordering::Acquire) && paced.take_if(|paced| is_gone(paced.swap_chain)).is_some())
    })
}

/// Stops limiting the swap chain a Vulkan driver presents with, now that the Vulkan calls themselves are seen.
pub fn dismiss_driver() {
    if IS_DRIVERS.load(Ordering::Acquire)
        && let Ok(mut paced) = PACED.try_lock()
        && IS_DRIVERS.swap(false, Ordering::AcqRel)
    {
        *paced = None;
    }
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
    if paced.as_ref().is_none_or(|paced| time - paced.last_present > ABANDONED.max(4 * period)) {
        let (api, timeline) = follow();
        IS_VULKAN.store(api == Api::Vulkan, Ordering::Release);
        IS_DRIVERS.store(api != Api::Vulkan && vulkan::is_driver_calling(), Ordering::Release);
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
