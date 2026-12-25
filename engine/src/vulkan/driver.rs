//! Finds the Vulkan drivers in the game and the functions they give it.
//!
//! The driver is asked directly, not through the Vulkan loader: its functions are the end every call reaches, whichever
//! overlays (RTSS, Steam, OBS) sit in between and however the game got its pointers. Those overlays never see our device.

use super::abi::*;
use minhook::MinHook;
use std::ffi::{CStr, c_char, c_void};
use std::mem::transmute;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::ProcessStatus::EnumProcessModules;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcess, INFINITE, SetEvent, WaitForSingleObject};
use windows::core::{PCWSTR, s, w};

/// Wakes `watch`; 0 until it starts.
static WAKE: AtomicUsize = AtomicUsize::new(0);

pub fn wake() {
    // SAFETY: the event is never closed.
    unsafe {
        let _ = SetEvent(HANDLE(WAKE.load(Ordering::Acquire) as *mut c_void));
    }
}

/// The loader's vkCreateDevice, which every game calls, without our hook; 0 until it is hooked.
static CREATE_DEVICE: AtomicUsize = AtomicUsize::new(0);
static HAS_NEW_DEVICE: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn device_created(card: Handle, info: *const DeviceCreateInfo, allocator: *const c_void, device: *mut Handle) -> VkResult {
    // SAFETY: stored before the hook is enabled.
    let original: CreateDevice = unsafe { transmute(CREATE_DEVICE.load(Ordering::Acquire)) };
    let result = unsafe { original(card, info, allocator, device) };
    if result >= SUCCESS {
        HAS_NEW_DEVICE.store(true, Ordering::Release);
        wake();
    }
    result
}

fn hook_create_device(vulkan: HMODULE) -> Option<()> {
    // SAFETY: the library is loaded and pinned before the hook goes in, and the hook has the type of the function.
    unsafe {
        let function = GetProcAddress(vulkan, s!("vkCreateDevice"))? as *mut c_void;
        if !pin(function as usize) {
            return None;
        }
        let original = MinHook::create_hook(function, device_created as *mut c_void).ok()?;
        CREATE_DEVICE.store(original as usize, Ordering::Release);
        MinHook::enable_hook(function).ok()
    }
}

/// Calls `found` with each driver the game uses, and `woken` whenever something may have changed, forever.
/// Drivers of programs that do not use Vulkan are left alone: NVIDIA's is the same file as its OpenGL driver.
///
/// A driver loaded after the engine is only touched once the game has a device: calling one while the game creates its
/// instance made a test program crash in 16 of 50 starts.
pub fn watch(mut found: impl FnMut(&Driver), woken: impl Fn()) {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn LdrRegisterDllNotification(flags: u32, notify: unsafe extern "system" fn(u32, *const c_void, *mut c_void), context: *mut c_void, cookie: *mut *mut c_void) -> i32;
    }
    /// Windows is in the middle of loading a library here, so nothing else is allowed.
    unsafe extern "system" fn notify(_: u32, _: *const c_void, _: *mut c_void) {
        wake();
    }
    let mut opened: Vec<HMODULE> = Vec::new();
    let mut is_ready = true;
    // SAFETY: the event outlives the notification, since neither is ever released.
    unsafe {
        let Ok(event) = CreateEventW(None, false, true, None) else { return };
        WAKE.store(event.0 as usize, Ordering::Release);
        let mut cookie = null_mut();
        if LdrRegisterDllNotification(0, notify, null_mut(), &mut cookie) < 0 {
            return;
        }
        loop {
            WaitForSingleObject(event, INFINITE);
            is_ready |= HAS_NEW_DEVICE.swap(false, Ordering::AcqRel);
            if let Ok(vulkan) = GetModuleHandleW(w!("vulkan-1.dll")) {
                if CREATE_DEVICE.load(Ordering::Acquire) == 0 {
                    hook_create_device(vulkan);
                }
                for module in modules().into_iter().filter(|_| is_ready) {
                    if !opened.contains(&module)
                        && let Some(driver) = Driver::open(module)
                    {
                        opened.push(module);
                        found(&driver);
                    }
                }
            }
            is_ready = false;
            woken();
        }
    }
}

fn modules() -> Vec<HMODULE> {
    let mut modules = vec![HMODULE::default(); 1024];
    let mut bytes = 0;
    // SAFETY: the size passed is the size of the buffer.
    if unsafe { EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), size_of_val(&modules[..]) as u32, &mut bytes) }.is_err() {
        return Vec::new();
    }
    modules.truncate(bytes as usize / size_of::<HMODULE>());
    modules
}

/// Only Vulkan drivers export this.
fn entry_point(module: HMODULE) -> Option<GetProcAddr> {
    // SAFETY: the export has this type in every driver.
    unsafe { GetProcAddress(module, s!("vk_icdGetInstanceProcAddr")).map(|function| transmute(function)) }
}

/// Keeps the library with this address loaded until the game ends, for a hook to live in it. Fails outside any library.
pub fn pin(address: usize) -> bool {
    let mut module = HMODULE::default();
    // SAFETY: the address is only looked up.
    unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, PCWSTR(address as *const u16), &mut module) }.is_ok()
}

/// Where a call to `function` really goes when someone else's hook, or ours, is a jump at its start.
/// SAFETY: `function` has to be the start of a function.
pub unsafe fn end_of_jumps(mut function: usize) -> usize {
    const MOST_JUMPS: usize = 8;
    for _ in 0..MOST_JUMPS {
        // SAFETY: every address here is code that a call would run, and the bytes read belong to the jump just recognized.
        function = unsafe {
            let code = function as *const u8;
            match (*code, *code.add(1)) {
                (0xE9, _) => (function + 5).wrapping_add_signed(code.add(1).cast::<i32>().read_unaligned() as isize),
                (0xFF, 0x25) => ((function + 6).wrapping_add_signed(code.add(2).cast::<i32>().read_unaligned() as isize) as *const usize).read_unaligned(),
                _ => return function,
            }
        };
    }
    function
}

/// Whether a Vulkan driver is among the callers: some present by drawing to a Direct3D swap chain of their own.
pub fn is_calling() -> bool {
    let mut callers = [null_mut(); 32];
    // SAFETY: the count is the size of the array, and the addresses are only looked up.
    unsafe {
        let count = RtlCaptureStackBackTrace(0, &mut callers, None);
        callers[..count as usize].iter().any(|&address| {
            let mut module = HMODULE::default();
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            GetModuleHandleExW(flags, PCWSTR(address as *const u16), &mut module).is_ok() && entry_point(module).is_some()
        })
    }
}

pub struct Driver {
    get_device: GetProcAddr,
    instance: Handle,
    device: Handle,
    destroy_instance: DestroyInstance,
    destroy_device: DestroyDevice,
}

impl Driver {
    /// Creates a device nobody sees, only to find the functions.
    fn open(module: HMODULE) -> Option<Self> {
        // SAFETY: each function has the type of its name, and every structure lives until its call returns.
        unsafe {
            let get = entry_point(module)?;
            if !pin(module.0 as usize) {
                return None;
            }
            let create_instance: CreateInstance = transmute(get(null_mut(), c"vkCreateInstance".as_ptr())?);
            let application = ApplicationInfo { kind: APPLICATION_INFO, next: null(), application_name: null(), application_version: 0, engine_name: null(), engine_version: 0, api_version: API_VERSION_1_3 };
            let extensions = [c"VK_KHR_surface".as_ptr()];
            let info = InstanceCreateInfo { kind: INSTANCE_CREATE_INFO, next: null(), flags: 0, application: &application, layer_count: 0, layers: null(), extension_count: 1, extensions: extensions.as_ptr() };
            let mut instance = null_mut();
            if create_instance(&info, null(), &mut instance) != SUCCESS {
                return None;
            }
            let destroy_instance: DestroyInstance = transmute(get(instance, c"vkDestroyInstance".as_ptr())?);
            let Some((get_device, device, destroy_device)) = create_device(get, instance) else {
                destroy_instance(instance, null());
                return None;
            };
            Some(Self { get_device, instance, device, destroy_instance, destroy_device })
        }
    }

    pub fn function(&self, name: &CStr) -> usize {
        // SAFETY: the device lives as long as `self`.
        unsafe { (self.get_device)(self.device, name.as_ptr()) }.map_or(0, |function| function as usize)
    }

    pub fn get_device_proc_addr(&self) -> GetProcAddr {
        self.get_device
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        // SAFETY: created by `open`, and no work was ever sent to the device.
        unsafe {
            (self.destroy_device)(self.device, null());
            (self.destroy_instance)(self.instance, null());
        }
    }
}

unsafe fn create_device(get: GetProcAddr, instance: Handle) -> Option<(GetProcAddr, Handle, DestroyDevice)> {
    // SAFETY: as in `Driver::open`.
    unsafe {
        let enumerate: EnumeratePhysicalDevices = transmute(get(instance, c"vkEnumeratePhysicalDevices".as_ptr())?);
        let list_extensions: EnumerateDeviceExtensions = transmute(get(instance, c"vkEnumerateDeviceExtensionProperties".as_ptr())?);
        let create: CreateDevice = transmute(get(instance, c"vkCreateDevice".as_ptr())?);
        let get_device: GetProcAddr = transmute(get(instance, c"vkGetDeviceProcAddr".as_ptr())?);
        // One card is enough; the call remarks when there are more.
        let (mut count, mut card) = (1, null_mut());
        if enumerate(instance, &mut count, &mut card) < SUCCESS || count == 0 {
            return None;
        }
        // The functions of an extension only exist in a device that has it on.
        let mut count = 0;
        list_extensions(card, null(), &mut count, null_mut());
        let mut available = vec![ExtensionProperties { name: [0; 256], version: 0 }; count as usize];
        list_extensions(card, null(), &mut count, available.as_mut_ptr());
        let is_available = |name: &CStr| available.iter().any(|extension| CStr::from_ptr(extension.name.as_ptr()) == name);
        let extensions: Vec<*const c_char> = [c"VK_KHR_swapchain", c"VK_KHR_synchronization2"].into_iter().filter(|name| is_available(name)).map(CStr::as_ptr).collect();
        let queue = DeviceQueueCreateInfo { kind: DEVICE_QUEUE_CREATE_INFO, next: null(), flags: 0, family: 0, count: 1, priorities: &1.0 };
        let info = DeviceCreateInfo {
            kind: DEVICE_CREATE_INFO,
            next: null(),
            flags: 0,
            queue_count: 1,
            queues: &queue,
            layer_count: 0,
            layers: null(),
            extension_count: extensions.len() as u32,
            extensions: extensions.as_ptr(),
            features: null(),
        };
        let mut device = null_mut();
        if create(card, &info, null(), &mut device) != SUCCESS {
            return None;
        }
        let destroy: DestroyDevice = transmute(get_device(device, c"vkDestroyDevice".as_ptr())?);
        Some((get_device, device, destroy))
    }
}
