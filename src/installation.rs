//! Localiza o RivaTuner Statistics Server instalado e o mantém aberto.

use crate::win::{from_wide, wide};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_SHOWMINNOACTIVE, SW_SHOWNORMAL};

pub struct Installation {
    directory: PathBuf,
}

impl Installation {
    pub fn find() -> Option<Self> {
        let (key, value) = (wide(r"SOFTWARE\Unwinder\RTSS"), wide("InstallDir"));
        let mut buffer = [0u16; 1024];
        let mut size = size_of_val(&buffer) as u32;
        // SAFETY: `size` informa os bytes de `buffer`, que vive até o fim da chamada.
        let status = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY, null_mut(), buffer.as_mut_ptr().cast(), &mut size)
        };
        let installation = Self { directory: from_wide(&buffer).into() };
        (status == 0 && installation.executable().is_file() && installation.hooks_library().is_file()).then_some(installation)
    }

    pub fn hooks_library(&self) -> PathBuf {
        self.directory.join("RTSSHooks64.dll")
    }

    pub fn profiles_directory(&self) -> PathBuf {
        self.directory.join("Profiles")
    }

    fn executable(&self) -> PathBuf {
        self.directory.join("RTSS.exe")
    }

    pub fn start_if_closed(&self) {
        if rtss_window().is_null() {
            open(&self.executable().to_string_lossy(), Some(&self.directory.to_string_lossy()), SW_SHOWMINNOACTIVE);
        }
    }
}

/// A janela do RTSS existe mesmo escondida na bandeja; nula com ele fechado.
pub fn rtss_window() -> HWND {
    ["RTSS", "RivaTuner Statistics Server"].into_iter().map(window_titled).find(|window| !window.is_null()).unwrap_or(null_mut())
}

fn window_titled(title: &str) -> HWND {
    // SAFETY: o título termina em zero e vive até o fim da chamada.
    unsafe { FindWindowW(null(), wide(title).as_ptr()) }
}

pub fn open_page(url: &str) {
    open(url, None, SW_SHOWNORMAL);
}

fn open(target: &str, directory: Option<&str>, show: i32) {
    let (verb, target, directory) = (wide("open"), wide(target), directory.map(wide));
    // SAFETY: todos os textos terminam em zero e vivem até o fim da chamada.
    unsafe {
        ShellExecuteW(null_mut(), verb.as_ptr(), target.as_ptr(), null(), directory.as_ref().map_or(null(), |d| d.as_ptr()), show);
    }
}
