//! Finds the frames that go to the screen through Vulkan, by hooking the functions of the driver.

mod abi;
mod driver;
mod timeline;

pub use driver::is_calling as is_driver_calling;

use crate::gpu::Timeline;
use crate::present::{self, pace};
use crate::present::Api;
use abi::*;
use driver::Driver;
use minhook::{MH_STATUS, MinHook};
use std::ffi::{CStr, c_void};
use std::mem::transmute;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use timeline::{Functions, PRESENTING, VulkanTimeline, note_work};

const PRESENT: usize = 0;
const ACQUIRE: usize = 1;
const CREATE_SWAPCHAIN: usize = 2;
const DESTROY_SWAPCHAIN: usize = 3;
const DESTROY_DEVICE: usize = 4;
const SUBMIT: usize = 5;
/// From here on, only what the driver has.
const REQUIRED: usize = 6;
const ACQUIRE2: usize = 6;
const SUBMIT2: usize = 7;
const SUBMIT2_KHR: usize = 8;
const NAMES: [&CStr; 9] = [
    c"vkQueuePresentKHR",
    c"vkAcquireNextImageKHR",
    c"vkCreateSwapchainKHR",
    c"vkDestroySwapchainKHR",
    c"vkDestroyDevice",
    c"vkQueueSubmit",
    c"vkAcquireNextImage2KHR",
    c"vkQueueSubmit2",
    c"vkQueueSubmit2KHR",
];

/// The hook on an overlay that is itself hooked to vkQueuePresentKHR.
const PRESENT_OVER: usize = NAMES.len();

struct Hooked {
    get_device_proc_addr: AtomicUsize,
    /// The functions the driver gives to games, and what to call in their place to skip our hooks.
    functions: [AtomicUsize; NAMES.len()],
    originals: [AtomicUsize; NAMES.len() + 1],
    /// How many images the game asked for since the last frame we saw.
    unseen: AtomicU32,
}

impl Hooked {
    const fn new() -> Self {
        Self {
            get_device_proc_addr: AtomicUsize::new(0),
            functions: [const { AtomicUsize::new(0) }; NAMES.len()],
            originals: [const { AtomicUsize::new(0) }; NAMES.len() + 1],
            unseen: AtomicU32::new(0),
        }
    }
}

/// A PC with two graphics cards can have two drivers in the game. Each gets its own copy of the hooks, which knows its originals.
static HOOKED: [Hooked; 3] = [const { Hooked::new() }; 3];

/// The device of each swap chain, which vkQueuePresentKHR does not say.
static SWAP_CHAINS: Mutex<Vec<(Object, usize)>> = Mutex::new(Vec::new());

/// Hooks each Vulkan driver the game loads. Does not return.
pub fn hook() {
    let hooks = [hooks::<0>(), hooks::<1>(), hooks::<2>()];
    let mut free = hooks.iter().zip(&HOOKED);
    let found = |driver: &Driver| {
        if let Some((hooks, hooked)) = free.next() {
            // Without its hooks the driver goes on as before, unlimited.
            let _ = install(driver, hooked, hooks);
        }
    };
    driver::watch(found, || {
        for (hooks, hooked) in hooks.iter().zip(&HOOKED) {
            if hooked.unseen.load(Ordering::Relaxed) >= UNSEEN_IMAGES {
                hooked.unseen.store(0, Ordering::Relaxed);
                let _ = install_present(hooked, hooks);
            }
        }
    });
}

/// After this many images without a frame, someone took our hook on vkQueuePresentKHR out.
const UNSEEN_IMAGES: u32 = 30;

fn hooks<const D: usize>() -> [*mut c_void; NAMES.len() + 1] {
    [
        present::<D, PRESENT> as *mut c_void,
        acquire::<D> as *mut c_void,
        create_swapchain::<D> as *mut c_void,
        destroy_swapchain::<D> as *mut c_void,
        destroy_device::<D> as *mut c_void,
        submit::<D, SUBMIT> as *mut c_void,
        acquire2::<D> as *mut c_void,
        submit::<D, SUBMIT2> as *mut c_void,
        submit::<D, SUBMIT2_KHR> as *mut c_void,
        present::<D, PRESENT_OVER> as *mut c_void,
    ]
}

/// Leaves the driver as it was unless all the required functions can be hooked.
fn install(driver: &Driver, hooked: &Hooked, hooks: &[*mut c_void; NAMES.len() + 1]) -> Result<(), MH_STATUS> {
    hooked.get_device_proc_addr.store(driver.get_device_proc_addr() as usize, Ordering::Release);
    let mut targets: Vec<usize> = Vec::new();
    for (i, name) in NAMES.iter().enumerate() {
        let target = driver.function(name);
        if i == PRESENT {
            hooked.functions[i].store(target, Ordering::Release);
            continue;
        }
        // Two names can be the same function.
        if i >= REQUIRED && (target == 0 || targets.contains(&target)) {
            continue;
        }
        // SAFETY: the driver stays loaded, and each hook has the type of the function it replaces.
        match unsafe { MinHook::create_hook(target as *mut c_void, hooks[i]) } {
            Ok(original) => {
                hooked.functions[i].store(target, Ordering::Release);
                hooked.originals[i].store(original as usize, Ordering::Release);
                targets.push(target);
            }
            Err(error) if i < REQUIRED => return Err(error),
            Err(_) => {}
        }
    }
    // SAFETY: created above. All together, so that the game's threads stop only once.
    unsafe {
        for &target in &targets {
            MinHook::queue_enable_hook(target as *mut c_void)?;
        }
        MinHook::apply_queued()?;
    }
    install_present(hooked, hooks)
}

/// Hooks vkQueuePresentKHR in the driver or, when an overlay is already there, in the overlay: RTSS puts its own hook back
/// over any other. Does nothing if ours is in place.
fn install_present(hooked: &Hooked, hooks: &[*mut c_void; NAMES.len() + 1]) -> Result<(), MH_STATUS> {
    let function = hooked.functions[PRESENT].load(Ordering::Acquire);
    if function == 0 {
        return Err(MH_STATUS::MH_ERROR_FUNCTION_NOT_FOUND);
    }
    // SAFETY: the driver stays loaded, and an overlay's hook has the type of the function it replaces.
    unsafe {
        let end = driver::end_of_jumps(function);
        if end == hooks[PRESENT] as usize || end == hooks[PRESENT_OVER] as usize {
            return Ok(());
        }
        let (target, slot) = if end != function && driver::pin(end) { (end, PRESENT_OVER) } else { (function, PRESENT) };
        match MinHook::create_hook(target as *mut c_void, hooks[slot]) {
            Ok(original) => hooked.originals[slot].store(original as usize, Ordering::Release),
            // Hooked before, and the original code was put back over our jump.
            Err(MH_STATUS::MH_ERROR_ALREADY_CREATED) => MinHook::disable_hook(target as *mut c_void)?,
            Err(error) => return Err(error),
        }
        MinHook::enable_hook(target as *mut c_void)
    }
}

/// The function without our hook. `T` has to be the type of the one at `index`.
unsafe fn original<const D: usize, T: Copy>(index: usize) -> T {
    const { assert!(size_of::<T>() == size_of::<usize>()) };
    let address = HOOKED[D].originals[index].load(Ordering::Acquire);
    // SAFETY: a hook only runs after its original is stored.
    unsafe { std::mem::transmute_copy(&address) }
}

unsafe extern "system" fn present<const D: usize, const SLOT: usize>(queue: Handle, info: *const PresentInfo) -> VkResult {
    // SAFETY: the game passes valid structures, here and in the hooks below.
    unsafe {
        let original: QueuePresent = original::<D, _>(SLOT);
        HOOKED[D].unseen.store(0, Ordering::Relaxed);
        let swap_chain = if (*info).swap_chain_count > 0 { *(*info).swap_chains } else { 0 };
        // Unknown only until the first image the game asks for.
        let Some(device) = device_of(swap_chain) else { return original(queue, info) };
        PRESENTING.set(queue);
        present::dismiss_driver();
        pace(swap_chain as usize, || (Api::Vulkan, follow::<D>(device)), || original(queue, info))
    }
}

fn follow<const D: usize>(device: Handle) -> Option<Box<dyn Timeline>> {
    let hooked = &HOOKED[D];
    // SAFETY: the driver's own function, and each one it returns has the type of its name.
    unsafe {
        let get: GetProcAddr = transmute(hooked.get_device_proc_addr.load(Ordering::Acquire));
        // Fences are only safe in a device whose end we will see, and a driver could give each device its own functions.
        for function in [DESTROY_DEVICE, SUBMIT] {
            if get(device, NAMES[function].as_ptr())? as usize != hooked.functions[function].load(Ordering::Acquire) {
                return None;
            }
        }
        let functions = Functions {
            submit: original::<D, _>(SUBMIT),
            create_fence: transmute::<Function, Option<CreateFence>>(get(device, c"vkCreateFence".as_ptr()))?,
            destroy_fence: transmute::<Function, Option<DestroyFence>>(get(device, c"vkDestroyFence".as_ptr()))?,
            reset_fences: transmute::<Function, Option<ResetFences>>(get(device, c"vkResetFences".as_ptr()))?,
            wait_for_fences: transmute::<Function, Option<WaitForFences>>(get(device, c"vkWaitForFences".as_ptr()))?,
        };
        Some(Box::new(VulkanTimeline::new(device, functions)?))
    }
}

fn device_of(swap_chain: Object) -> Option<Handle> {
    let swap_chains = SWAP_CHAINS.lock().ok()?;
    swap_chains.iter().find(|known| known.0 == swap_chain).map(|known| known.1 as Handle)
}

fn remember(swap_chain: Object, device: Handle) {
    let Ok(mut swap_chains) = SWAP_CHAINS.lock() else { return };
    match swap_chains.iter_mut().find(|known| known.0 == swap_chain) {
        Some(known) => known.1 = device as usize,
        None => swap_chains.push((swap_chain, device as usize)),
    }
}

fn note_image<const D: usize>(swap_chain: Object, device: Handle) {
    remember(swap_chain, device);
    if HOOKED[D].unseen.fetch_add(1, Ordering::Relaxed) + 1 == UNSEEN_IMAGES {
        driver::wake();
    }
}

unsafe extern "system" fn acquire<const D: usize>(device: Handle, swap_chain: Object, timeout: u64, semaphore: Object, fence: Object, image: *mut u32) -> VkResult {
    note_image::<D>(swap_chain, device);
    unsafe { original::<D, AcquireNextImage>(ACQUIRE)(device, swap_chain, timeout, semaphore, fence, image) }
}

unsafe extern "system" fn acquire2<const D: usize>(device: Handle, info: *const AcquireNextImageInfo, image: *mut u32) -> VkResult {
    unsafe {
        note_image::<D>((*info).swap_chain, device);
        original::<D, AcquireNextImage2>(ACQUIRE2)(device, info, image)
    }
}

/// A swap chain that replaces another, after a resize for example, goes on with its pace.
unsafe extern "system" fn create_swapchain<const D: usize>(device: Handle, info: *const SwapchainCreateInfo, allocator: *const c_void, swap_chain: *mut Object) -> VkResult {
    unsafe {
        let result = original::<D, CreateSwapchain>(CREATE_SWAPCHAIN)(device, info, allocator, swap_chain);
        if result >= SUCCESS {
            remember(*swap_chain, device);
            if (*info).old_swap_chain != 0 {
                present::rename((*info).old_swap_chain as usize, *swap_chain as usize);
            }
            present::rename(device as usize, *swap_chain as usize);
        }
        result
    }
}

unsafe extern "system" fn destroy_swapchain<const D: usize>(device: Handle, swap_chain: Object, allocator: *const c_void) {
    if swap_chain != 0 && !is_exiting() {
        if let Ok(mut swap_chains) = SWAP_CHAINS.lock() {
            swap_chains.retain(|known| known.0 != swap_chain);
        }
        // Under the name of the device, the pace waits for its next swap chain.
        present::rename(swap_chain as usize, device as usize);
    }
    unsafe { original::<D, DestroySwapchain>(DESTROY_SWAPCHAIN)(device, swap_chain, allocator) }
}

unsafe extern "system" fn destroy_device<const D: usize>(device: Handle, allocator: *const c_void) {
    if !device.is_null() && !is_exiting() {
        present::forget(|swap_chain| swap_chain == device as usize || device_of(swap_chain as Object) == Some(device));
        if let Ok(mut swap_chains) = SWAP_CHAINS.lock() {
            swap_chains.retain(|known| known.1 != device as usize);
        }
    }
    unsafe { original::<D, DestroyDevice>(DESTROY_DEVICE)(device, allocator) }
}

unsafe extern "system" fn submit<const D: usize, const FUNCTION: usize>(queue: Handle, count: u32, work: *const c_void, fence: Object) -> VkResult {
    if count > 0 {
        note_work(queue);
    }
    unsafe { original::<D, QueueSubmit>(FUNCTION)(queue, count, work, fence) }
}

/// Windows kills the other threads before the game's last cleanup, and one of them can have been holding a lock.
fn is_exiting() -> bool {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn RtlDllShutdownInProgress() -> u8;
    }
    // SAFETY: only reads a flag.
    unsafe { RtlDllShutdownInProgress() != 0 }
}
