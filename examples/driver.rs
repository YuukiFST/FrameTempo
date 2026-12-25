//! Sets the limit of the NVIDIA driver for a program, to measure it without the rest of FrameTempo.
//! cargo run --release --example driver -- <executable> [<fps>]
//! Without a number the limit is removed.

#[path = "../src/nvidia.rs"]
mod nvidia;
#[path = "../src/win.rs"]
#[allow(dead_code)]
mod win;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let driver = nvidia::Driver::open().expect("no NVIDIA card");
    let result = match arguments.get(1) {
        Some(fps) => driver.limit(&arguments[0], fps.parse().expect("the limit is not a number")),
        None => driver.forget(&arguments[0]),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
