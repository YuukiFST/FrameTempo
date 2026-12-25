//! Looks for anticheats in the folder a game was installed to.

use super::{Verdict, signatures};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

const DEEPEST: usize = 16;
const MOST_ENTRIES: usize = 100_000;
const ONLINE_GAME: Verdict = Verdict::Doubt("Online games can ban for foreign code");
const UNREADABLE: Verdict = Verdict::Doubt("Part of its folder can't be read");

/// Folders that hold one game in each subfolder.
const LIBRARIES: [&str; 10] =
    ["epic games", "gog games", "ea games", "origin games", "riot games", "xboxgames", "windowsapps", "games", "program files", "program files (x86)"];
/// Where engines put the executable, below the game's own folder.
const ENGINE_FOLDERS: [&str; 15] =
    ["bin", "bin32", "bin64", "win32", "win64", "x64", "x86_64", "release", "retail", "_retail_", "system", "game", "client", "live", "content"];

pub struct Install {
    root: PathBuf,
    /// The name of the folder inside `steamapps\common`, and `steamapps` itself.
    pub steam: Option<(String, PathBuf)>,
    /// The folders above the root, which may be the real one. Other programs live there, so only their direct entries count.
    above: Vec<PathBuf>,
}

impl Install {
    /// `None` when the root would be a whole drive or a folder shared by many programs.
    pub fn of(executable: &Path) -> Option<Self> {
        let folders: Vec<&Path> = executable.parent()?.ancestors().filter(|folder| folder.parent().is_some()).collect();
        if is_library(folders.first()?) || is_steam_library(folders[0]) {
            return None;
        }
        if let Some(root) = folders.iter().find(|folder| folder.parent().is_some_and(is_steam_library)) {
            let name = root.file_name()?.to_str()?.to_owned();
            let steamapps = root.parent()?.parent()?.to_owned();
            return Some(Self { root: root.to_path_buf(), steam: Some((name, steamapps)), above: Vec::new() });
        }
        let root = folders
            .iter()
            .rposition(|folder| has_store_marker(folder))
            .or_else(|| folders.iter().position(|folder| folder.parent().is_some_and(is_library)))
            // Unreal keeps the executable in `<root>\<project>\Binaries\Win64`.
            .or_else(|| folders.iter().rposition(|folder| name_of(folder) == "binaries").map(|binaries| binaries + 2))
            .or_else(|| folders.iter().position(|folder| !ENGINE_FOLDERS.contains(&name_of(folder).as_str())));
        let root = root.unwrap_or(usize::MAX).min(folders.len() - 1);
        let above = folders[root + 1..].iter().filter(|folder| !is_library(folder)).map(|folder| folder.to_path_buf()).collect();
        Some(Self { root: folders[root].to_owned(), steam: None, above })
    }

    /// GOG sells without DRM and lists the programs of each game, so a listed program is known and any other is not.
    pub fn inspect_gog(&self, executable: &Path) -> Verdict {
        let (Ok(entries), Ok(program)) = (fs::read_dir(&self.root), executable.strip_prefix(&self.root)) else { return UNREADABLE };
        let program = format!("\"{}\"", program.to_string_lossy().to_lowercase().replace('\\', "/"));
        let mut verdict = Verdict::Unknown;
        for entry in entries {
            let Ok(entry) = entry else { return UNREADABLE };
            let name = lowercase_name(&entry);
            let Some(game) = name.strip_prefix("goggame-").and_then(|name| name.strip_suffix(".info")) else { continue };
            if signatures::GOG_ONLINE_GAMES.contains(&game) {
                return ONLINE_GAME;
            }
            let Ok(info) = fs::read(entry.path()) else { return UNREADABLE };
            let info = String::from_utf8_lossy(&info).to_lowercase().replace(r"\\", "/");
            if !info.contains("\"gameid\"") {
                return UNREADABLE;
            }
            if info.contains(&program) {
                verdict = Verdict::Clean;
            }
        }
        verdict
    }

    pub fn inspect(&self) -> Verdict {
        let mut verdict = self.inspect_above();
        if matches!(verdict, Verdict::Protected(_)) {
            return verdict;
        }
        let mut pending = VecDeque::from([(self.root.clone(), 0)]);
        let mut seen = 0;
        while let Some((folder, depth)) = pending.pop_front() {
            let Ok(entries) = fs::read_dir(&folder) else {
                verdict = UNREADABLE;
                continue;
            };
            for entry in entries {
                seen += 1;
                if seen > MOST_ENTRIES {
                    return Verdict::Doubt("Its folder is too large to check");
                }
                let Some((entry, kind)) = entry.ok().and_then(|entry| entry.file_type().ok().map(|kind| (entry, kind))) else {
                    verdict = UNREADABLE;
                    continue;
                };
                match judge_name(&lowercase_name(&entry)) {
                    Verdict::Clean => {}
                    Verdict::Protected(anticheat) => return Verdict::Protected(anticheat),
                    doubt => verdict = doubt,
                }
                if kind.is_symlink() {
                    verdict = Verdict::Doubt("Its folder links to another one");
                } else if kind.is_dir() && depth == DEEPEST {
                    verdict = Verdict::Doubt("Its folder is too deep to check");
                } else if kind.is_dir() {
                    pending.push_back((entry.path(), depth + 1));
                }
            }
        }
        verdict
    }

    fn inspect_above(&self) -> Verdict {
        let mut verdict = Verdict::Clean;
        for folder in &self.above {
            let Ok(entries) = fs::read_dir(folder) else {
                verdict = UNREADABLE;
                continue;
            };
            for entry in entries {
                match entry.map_or(UNREADABLE, |entry| judge_name(&lowercase_name(&entry))) {
                    Verdict::Clean => {}
                    Verdict::Protected(anticheat) => return Verdict::Protected(anticheat),
                    doubt => verdict = doubt,
                }
            }
        }
        verdict
    }
}

fn judge_name(name: &str) -> Verdict {
    if let Some(anticheat) = signatures::owner(name).or_else(|| signatures::protected_game(name)) {
        Verdict::Protected(anticheat)
    } else if signatures::mentions_anticheat(name) {
        Verdict::Doubt("Its folder mentions an anticheat")
    } else if name.ends_with(".exe") && signatures::is_online_game(name) {
        ONLINE_GAME
    } else if name == ".build.info" {
        Verdict::Doubt("Battle.net games watch for foreign code")
    } else {
        Verdict::Clean
    }
}

/// Epic, GOG and EA leave these in the root of each game.
fn has_store_marker(folder: &Path) -> bool {
    let is_marker = |name: &str| [".egstore", "__installer"].contains(&name) || name.starts_with("goggame-");
    fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|entry| is_marker(&lowercase_name(&entry))))
}

fn is_library(folder: &Path) -> bool {
    LIBRARIES.contains(&name_of(folder).as_str())
}

fn is_steam_library(folder: &Path) -> bool {
    name_of(folder) == "common" && folder.parent().is_some_and(|parent| name_of(parent) == "steamapps")
}

fn name_of(folder: &Path) -> String {
    folder.file_name().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn lowercase_name(entry: &fs::DirEntry) -> String {
    entry.file_name().to_string_lossy().to_lowercase()
}
