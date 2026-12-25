//! Conversões de texto e erros do Windows usadas em todo o programa.

use std::fmt;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar, WideCharToMultiByte};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};

/// Uma falha que o usuário precisa ver, já com a frase em inglês da interface.
#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error {
    pub fn last_os(what: &str) -> Self {
        Self(format!("{what}: {}", std::io::Error::last_os_error()))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// O RTSS usa a página de código do sistema na API e na memória compartilhada.
pub fn to_ansi(text: &str) -> Result<Vec<u8>> {
    let source = wide(text);
    let mut out = vec![0u8; source.len() * 4];
    // SAFETY: as duas regiões pertencem a vetores vivos e os tamanhos são os deles.
    let written = unsafe {
        WideCharToMultiByte(CP_ACP, 0, source.as_ptr(), source.len() as i32, out.as_mut_ptr(), out.len() as i32, std::ptr::null(), std::ptr::null_mut())
    };
    if written == 0 {
        return Err(Error::last_os("Could not convert the game name"));
    }
    out.truncate(written as usize);
    Ok(out)
}

pub fn from_ansi(text: &[u8]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    if end == 0 {
        return String::new();
    }
    let mut out = vec![0u16; end];
    // SAFETY: a página ANSI nunca gera mais unidades UTF-16 do que bytes lidos.
    let written = unsafe { MultiByteToWideChar(CP_ACP, 0, text.as_ptr(), end as i32, out.as_mut_ptr(), out.len() as i32) };
    String::from_utf16_lossy(&out[..written as usize])
}

pub fn is_process_running(executable: &str) -> bool {
    // SAFETY: a estrutura leva o próprio tamanho, como a API pede, e o retrato é fechado no fim.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut has_entry = Process32FirstW(snapshot, &mut entry) != 0;
        let mut is_running = false;
        while has_entry && !is_running {
            is_running = from_wide(&entry.szExeFile).eq_ignore_ascii_case(executable);
            has_entry = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        is_running
    }
}
