//! FrameTempo's own limiter inside a game: puts it there and talks to it through shared memory.
//! Callers only attach to games `anticheat` cleared.

use crate::win::{Error, Handle, Result, wide};
use shared::{INTERVALS, MAGIC, Shared, VERSION, mapping_name};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, FARPROC};
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    FILE_MAP_READ, FILE_MAP_WRITE, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile, VirtualAllocEx, VirtualFreeEx,
};
use windows_sys::Win32::System::Threading::{
    CreateRemoteThread, LPTHREAD_START_ROUTINE, OpenProcess, PROCESS_CREATE_THREAD, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_WRITE, WaitForSingleObject,
};

#[path = "../engine/src/shared.rs"]
mod shared;

/// The library sits beside the program.
pub fn library() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name("FrameTempoEngine64.dll")
}

/// Whether the file is a program the engine can enter. An unreadable one is not.
pub fn is_64_bit(executable: &Path) -> bool {
    const HEADER_POSITION: u64 = 0x3C;
    const X64: u16 = 0x8664;
    let machine = || -> std::io::Result<u16> {
        let mut file = std::fs::File::open(executable)?;
        let (mut position, mut machine) = ([0; 4], [0; 2]);
        file.seek(SeekFrom::Start(HEADER_POSITION))?;
        file.read_exact(&mut position)?;
        // After the "PE\0\0" signature.
        file.seek(SeekFrom::Start(u64::from(u32::from_le_bytes(position)) + 4))?;
        file.read_exact(&mut machine)?;
        Ok(u16::from_le_bytes(machine))
    };
    machine().is_ok_and(|machine| machine == X64)
}

/// The engine of one open game.
pub struct Engine {
    shared: *const Shared,
}

/// What the game did since the last frames read.
pub struct EngineStats {
    pub frames: u32,
    /// Zero until the first limited frame.
    pub latency_ms: f64,
    /// The time between the last frames, oldest to newest, in milliseconds.
    pub intervals_ms: Vec<f64>,
}

impl Engine {
    /// `None` while the game has no engine or it is still starting.
    pub fn open(process_id: u32) -> Option<Self> {
        // SAFETY: the name ends in zero, and the view stays valid after the handle is closed.
        let base = unsafe {
            let mapping = OpenFileMappingW(FILE_MAP_READ | FILE_MAP_WRITE, 0, wide(&mapping_name(process_id)).as_ptr());
            if mapping.is_null() {
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size_of::<Shared>());
            CloseHandle(mapping);
            view.Value.cast::<Shared>().cast_const()
        };
        if base.is_null() {
            return None;
        }
        let engine = Self { shared: base };
        let shared = engine.shared();
        (shared.magic.load(Ordering::Acquire) == MAGIC && shared.version.load(Ordering::Relaxed) == VERSION).then_some(engine)
    }

    /// Loads the engine into the game. It answers to `open` a moment later.
    pub fn inject(process_id: u32, library: &Path) -> Result<()> {
        /// Loading takes milliseconds; a game that is itself starting up can hold it for longer.
        const LOADING_MS: u32 = 5000;
        let path = wide(&library.to_string_lossy());
        let size = size_of_val(path.as_slice());
        // SAFETY: the memory written belongs to the game and holds the path, which is what LoadLibraryW receives.
        // kernel32.dll has the same address in every process of this architecture.
        unsafe {
            let process = OpenProcess(PROCESS_CREATE_THREAD | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_OPERATION | PROCESS_VM_WRITE, 0, process_id);
            if process.is_null() {
                return Err(Error::last_os("Could not open the game"));
            }
            let process = Handle(process);
            let load = GetProcAddress(GetModuleHandleW(wide("kernel32.dll").as_ptr()), c"LoadLibraryW".as_ptr().cast());
            let remote = VirtualAllocEx(process.0, null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if remote.is_null() || WriteProcessMemory(process.0, remote, path.as_ptr().cast(), size, null_mut()) == 0 {
                return Err(Error::last_os("Could not reach the game"));
            }
            let thread = CreateRemoteThread(process.0, null(), 0, std::mem::transmute::<FARPROC, LPTHREAD_START_ROUTINE>(load), remote, 0, null_mut());
            if thread.is_null() {
                return Err(Error::last_os("Could not start the engine in the game"));
            }
            let thread = Handle(thread);
            // While the game may still read the path, it stays there: a few bytes lost are better than a crash.
            if WaitForSingleObject(thread.0, LOADING_MS) == 0 {
                VirtualFreeEx(process.0, remote, 0, MEM_RELEASE);
            }
        }
        Ok(())
    }

    /// Takes effect on the next frame. 0 removes the limit.
    pub fn limit(&self, fps: f64) {
        let period = if fps > 0.0 { 1e9 / fps } else { 0.0 };
        self.shared().period.store(period.to_bits(), Ordering::Relaxed);
    }

    pub fn stats(&self) -> EngineStats {
        let shared = self.shared();
        let ms = |value: &AtomicU32| f64::from(value.load(Ordering::Relaxed)) / 1000.0;
        let frames = shared.frames.load(Ordering::Acquire);
        let seen = (frames as usize).min(INTERVALS);
        let intervals_ms = (0..seen).map(|i| ms(&shared.intervals_us[(frames as usize - seen + i) % INTERVALS])).filter(|&ms| ms > 0.0).collect();
        EngineStats { frames, latency_ms: ms(&shared.latency_us), intervals_ms }
    }

    fn shared(&self) -> &Shared {
        // SAFETY: the view lives as long as `self`, and every field is an atomic, valid for any bits.
        unsafe { &*self.shared }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: mapped by `open`, and no reference to it is left.
        unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.shared.cast_mut().cast() }) };
    }
}
