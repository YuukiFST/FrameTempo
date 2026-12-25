//! Puts the pacer around every Present that goes through DXGI: Direct3D 10, 11 and 12.

use crate::clock::{MS, now};
use crate::d3d11::D3D11Timeline;
use crate::gpu::Timeline;
use crate::pacer::Pacer;
use crate::shared::Api;
use crate::{publish, wanted_period};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_MODE_DESC, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{DXGI_PRESENT_TEST, DXGI_SWAP_CHAIN_DESC, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGISwapChain, IDXGISwapChain1};
use windows::Win32::System::Memory::{PAGE_PROTECTION_FLAGS, PAGE_READWRITE, VirtualProtect};
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP};
use windows::core::{HRESULT, IUnknown, Interface, w};

/// Positions in the table of functions every DXGI swap chain shares.
const PRESENT: usize = 8;
const PRESENT1: usize = 22;

type PresentCall = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;
type Present1Call = unsafe extern "system" fn(*mut c_void, u32, u32, *const c_void) -> HRESULT;

static ORIGINAL_PRESENT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_PRESENT1: AtomicUsize = AtomicUsize::new(0);
static PACED: Mutex<Option<Paced>> = Mutex::new(None);
/// Set when the engine failed inside this game: from then on it only passes calls along.
static IS_BROKEN: AtomicBool = AtomicBool::new(false);

/// The swap chain being limited. A game can have others, such as a launcher's or a tool window's.
struct Paced {
    swap_chain: usize,
    api: Api,
    pacer: Pacer,
    last_present: i64,
}

pub fn hook() -> windows::core::Result<()> {
    let table = swap_chain_functions()?;
    // SAFETY: the table belongs to dxgi.dll, which the engine keeps loaded, and each slot holds a function of the given type.
    unsafe {
        replace(table.add(PRESENT), present as *const () as usize, &ORIGINAL_PRESENT)?;
        replace(table.add(PRESENT1), present1 as *const () as usize, &ORIGINAL_PRESENT1)
    }
}

/// Swaps one entry of the table, keeping the previous one first: the game may call it at any moment.
unsafe fn replace(slot: *mut usize, function: usize, original: &AtomicUsize) -> windows::core::Result<()> {
    unsafe {
        let mut protection = PAGE_PROTECTION_FLAGS(0);
        VirtualProtect(slot.cast(), size_of::<usize>(), PAGE_READWRITE, &mut protection)?;
        let slot_value = AtomicUsize::from_ptr(slot);
        original.store(slot_value.load(Ordering::Acquire), Ordering::Release);
        slot_value.store(function, Ordering::Release);
        VirtualProtect(slot.cast(), size_of::<usize>(), protection, &mut protection)
    }
}

/// Creates a swap chain nobody sees, only to find the functions.
fn swap_chain_functions() -> windows::core::Result<*mut usize> {
    // SAFETY: plain creation calls; everything created here is released before returning, and the table outlives it.
    unsafe {
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("FrameTempo"), WS_POPUP, 0, 0, 8, 8, None, None, None, None)?;
        let description = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC { Width: 8, Height: 8, Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..Default::default() },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 1,
            OutputWindow: window,
            Windowed: true.into(),
            ..Default::default()
        };
        let create = |driver| {
            let (mut swap_chain, mut device): (Option<IDXGISwapChain>, Option<ID3D11Device>) = (None, None);
            D3D11CreateDeviceAndSwapChain(None, driver, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&description), Some(&mut swap_chain), Some(&mut device), None, None)?;
            // Present1 only exists in the table of the newer interface.
            swap_chain.ok_or_else(windows::core::Error::empty)?.cast::<IDXGISwapChain1>()
        };
        let table = create(D3D_DRIVER_TYPE_WARP).or_else(|_| create(D3D_DRIVER_TYPE_HARDWARE)).map(|swap_chain| *Interface::as_raw(&swap_chain).cast::<*mut usize>());
        let _ = DestroyWindow(window);
        table
    }
}

unsafe extern "system" fn present(swap_chain: *mut c_void, sync: u32, flags: u32) -> HRESULT {
    // SAFETY: the slot held this function before the hook.
    let original: PresentCall = unsafe { std::mem::transmute(ORIGINAL_PRESENT.load(Ordering::Acquire)) };
    pace(swap_chain, flags, || unsafe { original(swap_chain, sync, flags) })
}

unsafe extern "system" fn present1(swap_chain: *mut c_void, sync: u32, flags: u32, parameters: *const c_void) -> HRESULT {
    // SAFETY: as in `present`.
    let original: Present1Call = unsafe { std::mem::transmute(ORIGINAL_PRESENT1.load(Ordering::Acquire)) };
    pace(swap_chain, flags, || unsafe { original(swap_chain, sync, flags, parameters) })
}

fn pace(swap_chain: *mut c_void, flags: u32, original: impl Fn() -> HRESULT) -> HRESULT {
    if flags & DXGI_PRESENT_TEST.0 != 0 || IS_BROKEN.load(Ordering::Relaxed) {
        return original();
    }
    // Taken only when one Present happens inside another or two swap chains present at once.
    let Ok(mut paced) = PACED.try_lock() else { return original() };
    let period = wanted_period();
    if !guarded(|| before(&mut paced, swap_chain, period)) {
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
fn before(paced: &mut Option<Paced>, swap_chain: *mut c_void, period: i64) -> bool {
    /// How long the limited swap chain can go without a frame before another takes its place.
    const ABANDONED: i64 = 500 * MS;
    let id = swap_chain as usize;
    let time = now();
    if paced.as_ref().is_none_or(|paced| paced.swap_chain != id && time - paced.last_present > ABANDONED) {
        let (api, timeline) = follow(swap_chain);
        *paced = Some(Paced { swap_chain: id, api, pacer: Pacer::new(timeline), last_present: time });
    }
    let Some(paced) = paced.as_mut().filter(|paced| paced.swap_chain == id) else { return false };
    paced.last_present = time;
    paced.pacer.before_present(period);
    true
}

fn follow(swap_chain: *mut c_void) -> (Api, Option<Box<dyn Timeline>>) {
    // SAFETY: the game is calling a method of this object, so it is alive during the call.
    let Some(unknown) = (unsafe { IUnknown::from_raw_borrowed(&swap_chain) }) else { return (Api::Other, None) };
    let Ok(swap_chain) = unknown.cast::<IDXGISwapChain>() else { return (Api::Other, None) };
    // SAFETY: a query on a live object.
    if let Ok(device) = unsafe { swap_chain.GetDevice::<ID3D11Device>() } {
        return (Api::D3D11, D3D11Timeline::new(&device).map(|timeline| Box::new(timeline) as Box<dyn Timeline>));
    }
    (Api::Other, None)
}
