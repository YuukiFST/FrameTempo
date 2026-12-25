//! Decides whether FrameTempo's own engine may enter a game. A wrong "clean" can get the player banned and a wrong
//! "protected" only costs some latency, so whatever can't be read counts as a doubt.

mod files;
mod process;
mod signatures;
mod steam;

use files::Install;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Clean,
    /// The name of the anticheat.
    Protected(&'static str),
    /// A short reason, worded for the interface.
    Doubt(&'static str),
}

/// Reads the whole folder of the game, so call it outside the window's thread and right before entering the game.
/// Without `process_id` the answer only covers the files and the services.
pub fn inspect(executable_path: &str, process_id: Option<u32>) -> Verdict {
    // From the least to the most intrusive: the process is only opened when nothing else spoke against the game.
    let verdict = inspect_files(executable_path);
    if verdict != Verdict::Clean {
        return verdict;
    }
    let verdict = process::inspect_services();
    if verdict != Verdict::Clean {
        return verdict;
    }
    process_id.map_or(Verdict::Clean, |process_id| process::inspect(process_id, executable_path))
}

fn inspect_files(executable_path: &str) -> Verdict {
    let executable = executable_path.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    if let Some(anticheat) = signatures::protected_game(&executable).or_else(|| signatures::owner(&executable)) {
        return Verdict::Protected(anticheat);
    }
    if !is_real_path(executable_path) {
        return Verdict::Doubt("Its real folder wasn't found");
    }
    let Some(install) = Install::of(Path::new(executable_path)) else {
        return Verdict::Doubt("It has no folder of its own");
    };
    let folder = install.inspect();
    if matches!(folder, Verdict::Protected(_)) {
        return folder;
    }
    let store = install.steam.as_ref().map_or(Verdict::Clean, |(folder, steamapps)| steam::inspect(folder, steamapps));
    if matches!(store, Verdict::Protected(_)) {
        return store;
    }
    if folder == Verdict::Clean { store } else { folder }
}

/// Links, short names, network shares and characters lost in RTSS's code page would send the search to the wrong folder.
fn is_real_path(path: &str) -> bool {
    let Ok(real) = std::fs::canonicalize(path) else { return false };
    real.is_file() && real.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase() == path.to_lowercase()
}
