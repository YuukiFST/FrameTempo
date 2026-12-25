//! Decides whether FrameTempo's own engine may enter a game. A wrong "clean" can get the player banned and a wrong
//! "protected" only costs some latency, so whatever can't be read counts as a doubt, and silence is not an answer.

mod files;
mod process;
mod signatures;
mod steam;

use files::Install;
use std::path::Path;

/// In order of severity, so `max` keeps the worst of two answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The store's data says that the game is played alone or sold without DRM, and nothing speaks against it.
    Clean,
    /// Nothing speaks against the game nor for it. The only answer the player may overrule.
    Unknown,
    /// A short reason, worded for the interface.
    Doubt(&'static str),
    /// The name of the anticheat.
    Protected(&'static str),
}

/// Reads the whole folder of the game, so call it outside the window's thread and right before entering the game.
/// Without `process_id` the answer only covers the files and what runs on the PC.
/// Windows can give the id of a closed game to another program: open the process first and enter through that same handle.
pub fn inspect(executable_path: &str, process_id: Option<u32>) -> Verdict {
    // From the least to the most intrusive: the process is only opened when nothing else spoke against the game.
    let mut verdict = inspect_files(executable_path);
    if verdict <= Verdict::Unknown {
        verdict = verdict.max(process::inspect_running());
    }
    if verdict <= Verdict::Unknown
        && let Some(process_id) = process_id
    {
        verdict = verdict.max(process::inspect(process_id, executable_path));
    }
    verdict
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
    let store = match &install.steam {
        Some((folder, steamapps)) => steam::inspect(folder, steamapps),
        None => install.inspect_gog(Path::new(executable_path)),
    };
    folder.max(store)
}

/// Links, short names, network shares and characters lost in RTSS's code page would send the search to the wrong folder.
fn is_real_path(path: &str) -> bool {
    let Ok(real) = std::fs::canonicalize(path) else { return false };
    real.is_file() && real.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase() == path.to_lowercase()
}
