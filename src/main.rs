//! FrameTempo: limita o FPS de cada jogo pelo RTSS e mantém a latência baixa sozinho.
#![windows_subsystem = "windows"]
#![allow(non_snake_case)] // O nome do executável.

mod app;
mod buttons;
mod controls;

mod frame;
mod icons;
mod installation;
mod layout;
mod live;
mod paint;
mod profiles;
mod readings;
mod settings;
mod slider;
mod tuning;
mod view;
mod win;
mod window;

use win::wide;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

fn main() {
    // Sem console, uma falha inesperada fecharia o programa em silêncio.
    std::panic::set_hook(Box::new(|failure| {
        let text = wide(&format!("FrameTempo stopped working.\n\n{failure}"));
        // SAFETY: os textos terminam em zero e vivem até a janela fechar.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), wide("FrameTempo").as_ptr(), MB_ICONERROR) };
    }));
    window::run();
}
