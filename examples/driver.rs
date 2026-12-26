//! Sets the limit of the NVIDIA driver for a program, to measure it without the rest of FrameTempo.
//! cargo run --release --example driver -- <executable> [<fps>]
//! Without a number the limit is removed. With "short" or "long" only the queue in front of the card changes, as for the games on RTSS.

#[path = "../src/nvidia.rs"]
mod nvidia;
#[path = "../src/win.rs"]
#[allow(dead_code)]
mod win;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let driver = nvidia::Driver::open().expect("no NVIDIA card");
    let started = std::time::Instant::now();
    let result = match arguments.get(1) {
        Some(queue) if queue == "short" || queue == "long" => driver.shorten_queues([(arguments[0].as_str(), queue == "short")]),
        Some(fps) => driver.limit(&arguments[0], fps.parse().expect("the limit is not a number")),
        None => driver.forget(&arguments[0]),
    };
    eprintln!("{:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
