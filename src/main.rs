//! FrameTempo: limits each game's FPS, with its own engine, RTSS or the graphics driver, and keeps latency low on its own.
#![windows_subsystem = "windows"]
#![allow(non_snake_case)] // The executable's name.

mod alone;
mod anticheat;
mod app;
mod buttons;
mod controls;
mod engine;
mod frame;
mod gpu;
mod icons;
mod installation;
mod layout;
mod live;
mod nvidia;
mod paint;
mod profiles;
mod programs;
mod queues;
mod readings;
mod routes;
mod settings;
mod slider;
mod store;
mod tuning;
mod view;
mod win;
mod window;

use win::wide;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

fn main() {
    // Without a console, an unexpected failure would close the program silently.
    std::panic::set_hook(Box::new(|failure| {
        let text = wide(&format!("FrameTempo stopped working.\n\n{failure}"));
        // SAFETY: the texts end in zero and live until the window closes.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), wide("FrameTempo").as_ptr(), MB_ICONERROR) };
    }));
    window::run();
}
