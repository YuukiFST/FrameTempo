//! The programs with a window large enough to be a game, for when RTSS is not there to tell which ones draw frames.

use crate::win::{Handle, from_wide};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW};
use windows_sys::core::BOOL;

/// Their paths, front to back.
pub fn open_programs() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    // SAFETY: `visit` gets back the vector, which lives until the enumeration ends.
    unsafe { EnumWindows(Some(visit), &raw mut found as LPARAM) };
    found
}

unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
    const SMALLEST: (i32, i32) = (640, 360);
    // SAFETY: called by `open_programs`, with its vector; the windows are only queried.
    unsafe {
        let found = &mut *(found as *mut Vec<String>);
        let (mut area, mut process_id) = (RECT::default(), 0);
        GetWindowRect(window, &mut area);
        GetWindowThreadProcessId(window, &mut process_id);
        let is_large = area.right - area.left >= SMALLEST.0 && area.bottom - area.top >= SMALLEST.1;
        let is_program = IsWindowVisible(window) != 0 && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0;
        if is_large
            && is_program
            && process_id != GetCurrentProcessId()
            && let Some(path) = path_of(process_id).filter(|path| !is_from_windows(path) && !found.contains(path))
        {
            found.push(path);
        }
    }
    1
}

fn path_of(process_id: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: `length` is the size of `path`, and the handle is closed at the end.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
        if process.is_null() {
            return None;
        }
        let process = Handle(process);
        (QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) != 0).then(|| from_wide(&path))
    }
}

fn is_from_windows(path: &str) -> bool {
    let windows = std::env::var("SystemRoot").unwrap_or_default().to_lowercase();
    !windows.is_empty() && path.to_lowercase().starts_with(&format!("{windows}\\"))
}
