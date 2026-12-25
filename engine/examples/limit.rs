//! Puts the engine in an open program, to develop it without the rest of FrameTempo.
//! cargo run --release --example limit -- <executable> <fps> [<seconds> <fps>]...
//! Each extra pair waits that long and then changes the limit. Prints the reserve and the latency once a second until the program closes.
//! With ASYNC in the environment every frame leaves as soon as it is ready.

#[path = "../../src/engine.rs"]
#[allow(dead_code)]
mod engine;
#[path = "../../src/win.rs"]
#[allow(dead_code)]
mod win;

use engine::Engine;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| arguments.get(i).and_then(|text| text.parse::<f64>().ok());
    let library = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("FrameTempoEngine64.dll");
    let process = loop {
        if let Some(process) = find(&arguments[0]) {
            break process;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    std::thread::sleep(Duration::from_secs(1));
    if Engine::open(process).is_none() {
        Engine::inject(process, &library).unwrap();
    }
    let engine = loop {
        if let Some(engine) = Engine::open(process) {
            break engine;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let is_async = std::env::var_os("ASYNC").is_some();
    engine.limit(number(1).unwrap(), is_async);
    let started = Instant::now();
    let mut next = 2;
    while find(&arguments[0]) == Some(process) {
        if let (Some(seconds), Some(fps)) = (number(next), number(next + 1)) {
            if started.elapsed().as_secs_f64() >= seconds {
                engine.limit(fps, is_async);
                next += 2;
            }
        }
        let stats = engine.stats();
        let average = stats.intervals_ms.iter().sum::<f64>() / stats.intervals_ms.len().max(1) as f64;
        eprintln!("frames {} fps {:.1} latency {:.2} ", stats.frames, 1000.0 / average, stats.latency_ms);
        std::thread::sleep(Duration::from_millis(if number(next).is_some() { 20 } else { 1000 }));
    }
}

fn find(executable: &str) -> Option<u32> {
    // SAFETY: the structure carries its own size, as the API requires, and the snapshot is closed at the end.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut has_entry = Process32FirstW(snapshot, &mut entry) != 0;
        let mut found = None;
        while has_entry && found.is_none() {
            found = win::from_wide(&entry.szExeFile).eq_ignore_ascii_case(executable).then_some(entry.th32ProcessID);
            has_entry = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}
