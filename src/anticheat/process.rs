//! Looks at the open game and at the services and programs running on the PC, with the least access that answers each question.

use super::{Verdict, signatures};
use crate::win::from_wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_BAD_LENGTH, ERROR_MORE_DATA, ERROR_NO_MORE_FILES, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TokenIsAppContainer};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPMODULE,
    TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_ENUMERATE_SERVICE,
    SERVICE_ACTIVE, SERVICE_DRIVER, SERVICE_WIN32,
};
use windows_sys::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_UNKNOWN;
use windows_sys::Win32::System::Threading::{
    GetProcessInformation, IsWow64Process2, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_PROTECTION_LEVEL_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROTECTION_LEVEL_NONE, ProcessProtectionLevelInfo, QueryFullProcessImageNameW,
};

const LONGEST_PATH: usize = 32_768;
const SNAPSHOT_ATTEMPTS: usize = 5;
/// The most `EnumServicesStatusExW` accepts, in bytes.
const SERVICES_BUFFER: usize = 256 * 1024;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and has no other owner.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn inspect(process_id: u32, executable_path: &str) -> Verdict {
    judge(process_id, executable_path).unwrap_or(Verdict::Doubt("Windows won't let its process be checked"))
}

/// `None` when Windows refuses an answer.
fn judge(process_id: u32, executable_path: &str) -> Option<Verdict> {
    // SAFETY: no pointers are involved.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return None;
    }
    let process = Handle(process);
    if image_path(&process)?.to_lowercase() != executable_path.to_lowercase() {
        return Some(Verdict::Doubt("The open process is another program"));
    }
    if is_protected(&process)? {
        return Some(Verdict::Doubt("Windows protects its process"));
    }
    if is_32_bit(&process)? {
        return Some(Verdict::Doubt("It is a 32-bit game"));
    }
    if is_in_app_container(&process)? {
        return Some(Verdict::Doubt("It runs in a Windows sandbox"));
    }
    let modules = modules(process_id)?;
    if let Some(anticheat) = modules.iter().find_map(|module| signatures::owner(module)) {
        return Some(Verdict::Protected(anticheat));
    }
    if modules.iter().any(|module| signatures::mentions_anticheat(module)) {
        return Some(Verdict::Doubt("It loaded an unknown anticheat"));
    }
    Some(Verdict::Clean)
}

fn image_path(process: &Handle) -> Option<String> {
    let mut path = vec![0u16; LONGEST_PATH];
    let mut length = path.len() as u32;
    // SAFETY: `length` gives the size of `path`, which lives until the call ends.
    let is_read = unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) } != 0;
    is_read.then(|| from_wide(&path))
}

fn is_protected(process: &Handle) -> Option<bool> {
    let mut level = PROCESS_PROTECTION_LEVEL_INFORMATION { ProtectionLevel: 0 };
    let size = size_of_val(&level) as u32;
    // SAFETY: `size` gives the size of `level`, the structure this class fills.
    let is_read = unsafe { GetProcessInformation(process.0, ProcessProtectionLevelInfo, (&raw mut level).cast(), size) } != 0;
    is_read.then_some(level.ProtectionLevel != PROTECTION_LEVEL_NONE)
}

fn is_32_bit(process: &Handle) -> Option<bool> {
    let (mut machine, mut native) = (0, 0);
    // SAFETY: both outputs live until the call ends.
    let is_read = unsafe { IsWow64Process2(process.0, &mut machine, &mut native) } != 0;
    is_read.then_some(machine != IMAGE_FILE_MACHINE_UNKNOWN)
}

fn is_in_app_container(process: &Handle) -> Option<bool> {
    let mut token = null_mut();
    // SAFETY: `token` lives until the call ends.
    if unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let token = Handle(token);
    let (mut answer, mut written) = (0u32, 0);
    // SAFETY: this class fills a u32, the size given.
    let is_read = unsafe { GetTokenInformation(token.0, TokenIsAppContainer, (&raw mut answer).cast(), size_of::<u32>() as u32, &mut written) } != 0;
    is_read.then_some(answer != 0)
}

/// The names of the modules, in lowercase. `None` unless the whole list was read.
fn modules(process_id: u32) -> Option<Vec<String>> {
    let snapshot = module_snapshot(process_id)?;
    // SAFETY: the structure is plain data and carries its own size, as the API requires.
    let mut entry = MODULEENTRY32W { dwSize: size_of::<MODULEENTRY32W>() as u32, ..unsafe { std::mem::zeroed() } };
    let mut names = Vec::new();
    // SAFETY: the snapshot is open and `entry` lives until each call ends.
    let mut has_entry = unsafe { Module32FirstW(snapshot.0, &mut entry) } != 0;
    while has_entry {
        names.push(from_wide(&entry.szModule).to_lowercase());
        // SAFETY: as above.
        has_entry = unsafe { Module32NextW(snapshot.0, &mut entry) } != 0;
    }
    // SAFETY: only reads the error of the last call.
    let is_complete = unsafe { GetLastError() } == ERROR_NO_MORE_FILES;
    (is_complete && !names.is_empty()).then_some(names)
}

/// Windows asks to try again when the list changes while it is copied.
fn module_snapshot(process_id: u32) -> Option<Handle> {
    for _ in 0..SNAPSHOT_ATTEMPTS {
        // SAFETY: no pointers are involved.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, process_id) };
        if snapshot != INVALID_HANDLE_VALUE {
            return Some(Handle(snapshot));
        }
        // SAFETY: only reads the error of the last call.
        if unsafe { GetLastError() } != ERROR_BAD_LENGTH {
            return None;
        }
    }
    None
}

/// An anticheat that is running may look at every program on the PC, not only at its own game.
pub fn inspect_running() -> Verdict {
    let Some(services) = running_services() else { return Verdict::Doubt("Windows won't list the running services") };
    let Some(programs) = running_programs() else { return Verdict::Doubt("Windows won't list the running programs") };
    let names = || services.iter().chain(&programs);
    let is_running = |anticheat: &str| names().any(|name| signatures::owner(name) == Some(anticheat));
    // PunkBuster's service starts with Windows and does nothing until one of its games opens.
    let is_anticheat = |name: &String| match signatures::owner(name) {
        Some(anticheat) => anticheat != signatures::PUNKBUSTER,
        None => signatures::mentions_anticheat(name),
    };
    if is_running(signatures::VANGUARD) {
        Verdict::Doubt("Vanguard is running on this PC")
    } else if is_running(signatures::FACEIT) {
        Verdict::Doubt("FACEIT's anticheat is running on this PC")
    } else if names().any(is_anticheat) {
        Verdict::Doubt("An anticheat is running on this PC")
    } else if programs.iter().any(|program| signatures::protected_game(program).is_some()) {
        Verdict::Doubt("A game with an anticheat is open")
    } else {
        Verdict::Clean
    }
}

/// The names of the open programs, in lowercase. Some anticheats run without a service, as GameGuard does.
fn running_programs() -> Option<Vec<String>> {
    // SAFETY: no pointers are involved.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let snapshot = Handle(snapshot);
    // SAFETY: the structure is plain data and carries its own size, as the API requires.
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..unsafe { std::mem::zeroed() } };
    let mut names = Vec::new();
    // SAFETY: the snapshot is open and `entry` lives until each call ends.
    let mut has_entry = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while has_entry {
        names.push(from_wide(&entry.szExeFile).to_lowercase());
        // SAFETY: as above.
        has_entry = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    // SAFETY: only reads the error of the last call.
    let is_complete = unsafe { GetLastError() } == ERROR_NO_MORE_FILES;
    is_complete.then_some(names)
}

struct ServiceManager(SC_HANDLE);

impl Drop for ServiceManager {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and has no other owner.
        unsafe { CloseServiceHandle(self.0) };
    }
}

/// The names of the active services and drivers, short and long, in lowercase.
fn running_services() -> Option<Vec<String>> {
    // SAFETY: null means this computer and its default database.
    let manager = unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_ENUMERATE_SERVICE) };
    if manager.is_null() {
        return None;
    }
    let manager = ServiceManager(manager);
    // u64 gives the alignment the structures need.
    let mut buffer = vec![0u64; SERVICES_BUFFER / size_of::<u64>()];
    let (mut needed, mut count, mut resume) = (0, 0, 0);
    let mut names = Vec::new();
    loop {
        // SAFETY: the size is the one of `buffer`, and every output lives until the call ends.
        let is_last = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32 | SERVICE_DRIVER,
                SERVICE_ACTIVE,
                buffer.as_mut_ptr().cast(),
                SERVICES_BUFFER as u32,
                &mut needed,
                &mut count,
                &mut resume,
                null(),
            )
        } != 0;
        // SAFETY: only reads the error of the last call.
        if !is_last && (unsafe { GetLastError() } != ERROR_MORE_DATA || count == 0) {
            return None;
        }
        // SAFETY: Windows wrote `count` structures at the start of `buffer`.
        let services = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), count as usize) };
        for service in services {
            // SAFETY: both texts end in zero and are inside `buffer`.
            names.extend([service.lpServiceName, service.lpDisplayName].map(|text| unsafe { text_at(text) }.to_lowercase()));
        }
        if is_last {
            return Some(names);
        }
    }
}

/// # Safety
/// `text` points to UTF-16 that ends in zero.
unsafe fn text_at(text: *const u16) -> String {
    // SAFETY: the caller guarantees the zero that ends the count.
    unsafe {
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    }
}
