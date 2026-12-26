//! FrameTempo's own limiter. It runs inside a game without anticheat, put there by FrameTempo when the game opens.
#![allow(non_snake_case)] // The library's name.

mod beat;
mod clock;
mod d3d11;
mod d3d12;
mod dxgi;
mod gpu;
mod pacer;
mod present;
mod reserve;
mod shared;
mod vulkan;

use pacer::{Limit, Report};
use present::Api;
use shared::{INTERVALS, MAGIC, Shared, VERSION, mapping_name};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HMODULE, INVALID_HANDLE_VALUE};
use windows::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW};
use windows::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE};
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::{BOOL, HSTRING, PCWSTR};

static SHARED: OnceLock<&'static Shared> = OnceLock::new();

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        // SAFETY: allowed under the loader lock. The hooks point here, so the library stays until the game ends.
        unsafe {
            let _ = DisableThreadLibraryCalls(HMODULE(module.0));
            let mut pinned = HMODULE::default();
            let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, PCWSTR(DllMain as *const () as *const u16), &mut pinned);
        }
        // Unlike `thread::spawn`, a refusal from Windows does not panic, which here would end the game.
        let _ = std::thread::Builder::new().spawn(start);
    }
    true.into()
}

fn start() {
    let Some(shared) = create_shared() else { return };
    clock::use_finest_timer();
    if SHARED.set(shared).is_err() || dxgi::hook().is_err() {
        return;
    }
    shared.version.store(VERSION, Ordering::Relaxed);
    // From here on FrameTempo can write the limit.
    shared.magic.store(MAGIC, Ordering::Release);
    vulkan::hook();
}

/// `None` when the game already has an engine, from another folder or version: two would limit the same frames.
fn create_shared() -> Option<&'static Shared> {
    // SAFETY: the mapping has the size of `Shared`, starts zeroed, which is valid for its integers, and is never unmapped.
    unsafe {
        let name = HSTRING::from(mapping_name(GetCurrentProcessId()));
        let mapping = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size_of::<Shared>() as u32, &name).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mapping);
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Shared>());
        view.Value.cast::<Shared>().as_ref()
    }
}

fn wanted_limit() -> Limit {
    const SHORTEST: f64 = 100_000.0;
    const LONGEST: f64 = 10_000_000_000.0;
    let period = SHARED.get().map_or(0.0, |shared| f64::from_bits(shared.period.load(Ordering::Relaxed)));
    Limit {
        period: if (SHORTEST..=LONGEST).contains(&period) { period.round() as i64 } else { 0 },
        is_async: SHARED.get().is_some_and(|shared| shared.is_async.load(Ordering::Relaxed) != 0),
    }
}

fn publish(api: Api, report: &Report) {
    let Some(shared) = SHARED.get() else { return };
    let microseconds = |ns: i64| (ns / 1000).clamp(0, i64::from(u32::MAX)) as u32;
    let frame = shared.frames.load(Ordering::Relaxed);
    let last = shared.last_frame_ns.swap(report.released as u64, Ordering::Relaxed);
    if last != 0 {
        shared.intervals_us[frame as usize % INTERVALS].store(microseconds(report.released - last as i64), Ordering::Relaxed);
    }
    if let Some(latency) = report.latency {
        shared.latency_us.store(microseconds(latency), Ordering::Relaxed);
    }
    shared.reserve_us.store(microseconds(report.reserve), Ordering::Relaxed);
    shared.api.store(api as u32, Ordering::Relaxed);
    shared.frames.store(frame.wrapping_add(1), Ordering::Release);
}
