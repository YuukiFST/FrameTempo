//! Finds the queue a swap chain presents with, which Direct3D 12 does not tell, and notes when it receives work.

use crate::clock::now;
use crate::dxgi::replace;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain, IDXGISwapChain1};
use windows::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW};
use windows::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::{IUnknown, Interface, PCWSTR};

/// Where DXGI's swap chains keep their queue. Learned from swap chains of ours, because it changes with the version of Windows.
struct Places {
    /// The table of functions of the class the places belong to.
    class: usize,
    offsets: Vec<usize>,
}

static PLACES: OnceLock<Places> = OnceLock::new();

/// Learns where the queue is, if it is not known yet. It takes tens of milliseconds, so it happens away from the game's thread.
pub fn learn(swap_chain: &IDXGISwapChain) -> windows::core::Result<()> {
    struct Sources(IDXGIFactory2, ID3D12Device);
    // SAFETY: both are free-threaded.
    unsafe impl Send for Sources {}
    if PLACES.get().is_some() {
        return Ok(());
    }
    // SAFETY: queries on a live object.
    let sources = unsafe { Sources(swap_chain.GetParent()?, swap_chain.GetDevice()?) };
    let _ = std::thread::Builder::new().name("FrameTempo".into()).spawn(move || {
        let Sources(factory, device) = { sources };
        if let Some(places) = places(&factory, &device) {
            let _ = PLACES.set(places);
        }
    });
    Ok(())
}

/// The queue `swap_chain` presents with, or `None` unless every sign agrees.
pub fn find(swap_chain: &IDXGISwapChain) -> Option<ID3D12CommandQueue> {
    // SAFETY: queries on live objects. The address is of a queue the swap chain owns, as it is of the class the places belong to.
    unsafe {
        let device: ID3D12Device = swap_chain.GetDevice().ok()?;
        let address = address(swap_chain.as_raw())? as *mut c_void;
        let queue: ID3D12CommandQueue = IUnknown::from_raw_borrowed(&address)?.cast().ok()?;
        let mut owner: Option<ID3D12Device> = None;
        queue.GetDevice(&mut owner).ok()?;
        let is_right = queue.GetDesc().Type == D3D12_COMMAND_LIST_TYPE_DIRECT && owner?.cast::<IUnknown>().ok()? == device.cast::<IUnknown>().ok()?;
        is_right.then_some(queue)
    }
}

/// The address of the queue of a live swap chain, cheap enough to check on every frame: `ResizeBuffers1` can change it, and a new
/// swap chain can take the address of an old one.
pub unsafe fn address(swap_chain: *mut c_void) -> Option<usize> {
    let places = PLACES.get()?;
    // SAFETY: the caller has a live swap chain, and the offsets are only used on the class they were learned from.
    let field = |offset: usize| unsafe { swap_chain.byte_add(offset).cast::<usize>().read() };
    if field(0) != places.class {
        return None;
    }
    let first = field(*places.offsets.first()?);
    (first != 0 && places.offsets.iter().all(|&offset| field(offset) == first)).then_some(first)
}

fn places(factory: &IDXGIFactory2, device: &ID3D12Device) -> Option<Places> {
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: 8,
        Height: 8,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        ..Default::default()
    };
    // SAFETY: plain creation calls on live objects. The swap chains belong to no window, so the game's are left alone.
    unsafe {
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).ok()?;
        let first = factory.CreateSwapChainForComposition(&queue, &description, None).ok()?;
        let second = factory.CreateSwapChainForComposition(&queue, &description, None).ok()?;
        let class = first.as_raw().cast::<usize>().read();
        // What follows an object in memory may point to the queue by chance, but not after both.
        let others = offsets_of(&queue, &second);
        let offsets: Vec<usize> = offsets_of(&queue, &first).into_iter().filter(|offset| others.contains(offset)).collect();
        (!offsets.is_empty() && class == second.as_raw().cast::<usize>().read()).then_some(Places { class, offsets })
    }
}

fn offsets_of(queue: &ID3D12CommandQueue, swap_chain: &IDXGISwapChain1) -> Vec<usize> {
    const LARGEST_OBJECT: usize = 4096;
    let start = swap_chain.as_raw();
    let mut region = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: `region` has the size passed, and the reads below stay inside the committed region of the object.
    unsafe {
        VirtualQuery(Some(start), &mut region, size_of::<MEMORY_BASIC_INFORMATION>());
        let readable = (region.BaseAddress as usize + region.RegionSize).saturating_sub(start as usize);
        (0..readable.min(LARGEST_OBJECT) / size_of::<usize>())
            .map(|index| index * size_of::<usize>())
            .filter(|&offset| start.byte_add(offset).cast::<usize>().read_volatile() == queue.as_raw() as usize)
            .collect()
    }
}

/// Position in the table of functions of a command queue.
const EXECUTE_COMMAND_LISTS: usize = 10;

type ExecuteCall = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);

static HOOKED_TABLE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_EXECUTE: AtomicUsize = AtomicUsize::new(0);

/// Waits for the first work a queue receives for a frame.
struct Expected {
    queue: usize,
    /// Overlays and DXGI itself send work from inside Present, which is not the start of a frame.
    ignored_thread: Option<u32>,
    /// When it came.
    sent: Option<i64>,
}

static EXPECTED: Mutex<Option<Expected>> = Mutex::new(None);
/// The queue of `EXPECTED` until its work comes, then 0. Nearly every call of the game finds here that there is nothing to do.
static WATCHED_QUEUE: AtomicUsize = AtomicUsize::new(0);

/// Makes `expect` work for this queue. Without it the frames are still followed, but not the gaps between them.
pub fn hook(queue: &ID3D12CommandQueue) -> bool {
    // SAFETY: a live object starts with the address of its table, and the module that holds it is never unloaded from here on.
    unsafe {
        let table = queue.as_raw().cast::<*mut usize>().read();
        let hooked = HOOKED_TABLE.load(Ordering::Acquire);
        if hooked != 0 {
            return hooked == table as usize;
        }
        let mut module = HMODULE::default();
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, PCWSTR(table.cast()), &mut module).is_err() {
            return false;
        }
        HOOKED_TABLE.store(table as usize, Ordering::Release);
        replace(table.add(EXECUTE_COMMAND_LISTS), execute as *const () as usize, &ORIGINAL_EXECUTE).is_ok()
    }
}

/// Notes when `queue` receives its next work, not counting this thread's until `accept_every_thread`.
pub fn expect(queue: &ID3D12CommandQueue, ignores_this_thread: bool) {
    let Ok(mut expected) = EXPECTED.lock() else { return };
    // SAFETY: only reads the thread's number.
    let ignored_thread = ignores_this_thread.then(|| unsafe { GetCurrentThreadId() });
    let queue = queue.as_raw() as usize;
    *expected = Some(Expected { queue, ignored_thread, sent: None });
    WATCHED_QUEUE.store(queue, Ordering::Release);
}

pub fn accept_every_thread() {
    if let Ok(mut expected) = EXPECTED.lock()
        && let Some(expected) = &mut *expected
    {
        expected.ignored_thread = None;
    }
}

/// Stops waiting for work and returns when it came, if it did.
pub fn take_sent() -> Option<i64> {
    let mut expected = EXPECTED.lock().ok()?;
    WATCHED_QUEUE.store(0, Ordering::Release);
    expected.take()?.sent
}

unsafe extern "system" fn execute(queue: *mut c_void, count: u32, lists: *const *mut c_void) {
    if WATCHED_QUEUE.load(Ordering::Acquire) == queue as usize && count > 0 {
        note_work(queue as usize);
    }
    // SAFETY: the slot held this function before the hook.
    unsafe {
        let original: ExecuteCall = std::mem::transmute(ORIGINAL_EXECUTE.load(Ordering::Acquire));
        original(queue, count, lists);
    }
}

/// Called before the work is sent: how long sending takes varies far more than the card takes to start.
fn note_work(queue: usize) {
    let Ok(mut expected) = EXPECTED.lock() else { return };
    // SAFETY: only reads the thread's number.
    let thread = unsafe { GetCurrentThreadId() };
    if let Some(expected) = &mut *expected
        && expected.queue == queue
        && expected.sent.is_none()
        && expected.ignored_thread != Some(thread)
    {
        expected.sent = Some(now());
        WATCHED_QUEUE.store(0, Ordering::Release);
    }
}
