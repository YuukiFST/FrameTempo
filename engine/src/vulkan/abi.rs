//! The few Vulkan declarations the engine needs, as in the Khronos headers for 64-bit programs.

use std::ffi::{c_char, c_void};

/// Zero is success, a positive value a remark such as "timeout" and a negative one an error.
pub type VkResult = i32;
pub const SUCCESS: VkResult = 0;
pub const TIMEOUT: VkResult = 2;

/// Instances, devices and queues are pointers; the other objects are 64-bit numbers.
pub type Handle = *mut c_void;
pub type Object = u64;

pub type Function = Option<unsafe extern "system" fn()>;
pub type GetProcAddr = unsafe extern "system" fn(Handle, *const c_char) -> Function;

pub type CreateInstance = unsafe extern "system" fn(*const InstanceCreateInfo, *const c_void, *mut Handle) -> VkResult;
pub type DestroyInstance = unsafe extern "system" fn(Handle, *const c_void);
pub type EnumeratePhysicalDevices = unsafe extern "system" fn(Handle, *mut u32, *mut Handle) -> VkResult;
pub type EnumerateDeviceExtensions = unsafe extern "system" fn(Handle, *const c_char, *mut u32, *mut ExtensionProperties) -> VkResult;
pub type CreateDevice = unsafe extern "system" fn(Handle, *const DeviceCreateInfo, *const c_void, *mut Handle) -> VkResult;
pub type DestroyDevice = unsafe extern "system" fn(Handle, *const c_void);

pub type QueuePresent = unsafe extern "system" fn(Handle, *const PresentInfo) -> VkResult;
pub type AcquireNextImage = unsafe extern "system" fn(Handle, Object, u64, Object, Object, *mut u32) -> VkResult;
pub type AcquireNextImage2 = unsafe extern "system" fn(Handle, *const AcquireNextImageInfo, *mut u32) -> VkResult;
pub type CreateSwapchain = unsafe extern "system" fn(Handle, *const SwapchainCreateInfo, *const c_void, *mut Object) -> VkResult;
pub type DestroySwapchain = unsafe extern "system" fn(Handle, Object, *const c_void);
/// vkQueueSubmit and vkQueueSubmit2 differ only in the structure of the array.
pub type QueueSubmit = unsafe extern "system" fn(Handle, u32, *const c_void, Object) -> VkResult;

pub type CreateFence = unsafe extern "system" fn(Handle, *const FenceCreateInfo, *const c_void, *mut Object) -> VkResult;
pub type DestroyFence = unsafe extern "system" fn(Handle, Object, *const c_void);
pub type ResetFences = unsafe extern "system" fn(Handle, u32, *const Object) -> VkResult;
pub type WaitForFences = unsafe extern "system" fn(Handle, u32, *const Object, u32, u64) -> VkResult;

pub const APPLICATION_INFO: i32 = 0;
pub const INSTANCE_CREATE_INFO: i32 = 1;
pub const DEVICE_QUEUE_CREATE_INFO: i32 = 2;
pub const DEVICE_CREATE_INFO: i32 = 3;
pub const FENCE_CREATE_INFO: i32 = 8;
pub const API_VERSION_1_3: u32 = 1 << 22 | 3 << 12;

#[repr(C)]
pub struct ApplicationInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub application_name: *const c_char,
    pub application_version: u32,
    pub engine_name: *const c_char,
    pub engine_version: u32,
    pub api_version: u32,
}

#[repr(C)]
pub struct InstanceCreateInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub flags: u32,
    pub application: *const ApplicationInfo,
    pub layer_count: u32,
    pub layers: *const *const c_char,
    pub extension_count: u32,
    pub extensions: *const *const c_char,
}

#[repr(C)]
pub struct DeviceQueueCreateInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub flags: u32,
    pub family: u32,
    pub count: u32,
    pub priorities: *const f32,
}

#[repr(C)]
pub struct DeviceCreateInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub flags: u32,
    pub queue_count: u32,
    pub queues: *const DeviceQueueCreateInfo,
    pub layer_count: u32,
    pub layers: *const *const c_char,
    pub extension_count: u32,
    pub extensions: *const *const c_char,
    pub features: *const c_void,
}

#[repr(C)]
#[derive(Clone)]
pub struct ExtensionProperties {
    pub name: [c_char; 256],
    pub version: u32,
}

#[repr(C)]
pub struct FenceCreateInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub flags: u32,
}

#[repr(C)]
pub struct PresentInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub wait_count: u32,
    pub waits: *const Object,
    pub swap_chain_count: u32,
    pub swap_chains: *const Object,
    pub images: *const u32,
    pub results: *mut VkResult,
}

#[repr(C)]
pub struct AcquireNextImageInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub swap_chain: Object,
    pub timeout: u64,
    pub semaphore: Object,
    pub fence: Object,
    pub device_mask: u32,
}

#[repr(C)]
pub struct SwapchainCreateInfo {
    pub kind: i32,
    pub next: *const c_void,
    pub flags: u32,
    pub surface: Object,
    pub minimum_images: u32,
    pub format: i32,
    pub color_space: i32,
    pub extent: [u32; 2],
    pub array_layers: u32,
    pub usage: u32,
    pub sharing: i32,
    pub family_count: u32,
    pub families: *const u32,
    pub transform: i32,
    pub composite_alpha: i32,
    pub present_mode: i32,
    pub is_clipped: u32,
    pub old_swap_chain: Object,
}
