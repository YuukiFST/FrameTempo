//! Keeps the games and their limits without RTSS, and hands those our engine stays out of to the graphics driver.

use crate::nvidia::Driver;
use crate::profiles::GLOBAL;
use crate::settings::{LimitSettings, LimiterMode};
use crate::win::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
struct Entry {
    settings: LimitSettings,
    limiter: Limiter,
}

#[derive(Clone, Copy, PartialEq)]
enum Limiter {
    /// Copied from RTSS: the driver knows nothing about the game yet.
    Rtss,
    Driver,
    /// The driver was told to leave the game alone.
    Engine,
}

const LIMITERS: [(Limiter, &str); 3] = [(Limiter::Rtss, "rtss"), (Limiter::Driver, "driver"), (Limiter::Engine, "engine")];

type Entries = BTreeMap<String, Entry>;

pub struct Alone {
    entries: RefCell<Entries>,
    driver: Option<Driver>,
}

impl Alone {
    pub fn open() -> Self {
        let mut entries = load();
        entries.entry(GLOBAL.to_owned()).or_insert(Entry { settings: no_limit(), limiter: Limiter::Driver });
        Self { entries: RefCell::new(entries), driver: Driver::open() }
    }

    pub fn has_driver(&self) -> bool {
        self.driver.is_some()
    }

    pub fn list_games(&self) -> Vec<String> {
        self.entries.borrow().keys().filter(|game| *game != GLOBAL).cloned().collect()
    }

    pub fn read(&self, game: &str) -> LimitSettings {
        self.entry(game).map_or_else(no_limit, |entry| entry.settings)
    }

    pub fn write(&self, game: &str, settings: &LimitSettings) -> Result<()> {
        let limiter = if self.entry(game).is_some_and(|entry| entry.limiter == Limiter::Engine) { Limiter::Engine } else { Limiter::Driver };
        self.store(game, Entry { settings: *settings, limiter })
    }

    pub fn let_driver_in(&self, game: &str, is_allowed: bool) -> Result<()> {
        let settings = self.read(game);
        self.store(game, Entry { settings, limiter: if is_allowed { Limiter::Driver } else { Limiter::Engine } })
    }

    /// Returns what `restore` needs to put it back.
    pub fn delete(&self, game: &str) -> Result<Vec<u8>> {
        let Some(entry) = self.entry(game) else { return Err(Error("The game is not on the list.".to_owned())) };
        if let Some(driver) = &self.driver {
            driver.forget(game)?;
        }
        let key = self.key_of(game);
        self.entries.borrow_mut().remove(&key);
        save(&self.entries.borrow())?;
        Ok(line(&key, &entry).into_bytes())
    }

    pub fn restore(&self, backup: &[u8]) -> Result<()> {
        let Some((game, entry)) = parse(&String::from_utf8_lossy(backup)) else { return Ok(()) };
        self.store(&game, entry)
    }

    fn entry(&self, game: &str) -> Option<Entry> {
        self.entries.borrow().get(&self.key_of(game)).copied()
    }

    /// The name as it was first written, since Windows ignores the case.
    fn key_of(&self, game: &str) -> String {
        self.entries.borrow().keys().find(|name| name.eq_ignore_ascii_case(game)).cloned().unwrap_or_else(|| game.to_owned())
    }

    /// The driver goes first: a limit it refused must not look as if it were on.
    fn store(&self, game: &str, entry: Entry) -> Result<()> {
        let old = self.entry(game);
        if let Some(driver) = &self.driver
            && old.map(|old| (old.limiter, driver_limit(&old))) != Some((entry.limiter, driver_limit(&entry)))
        {
            if game != GLOBAL || entry.settings.fps > 0.0 {
                driver.limit(game, driver_limit(&entry))?;
            } else if old.is_some_and(|old| has_driver_setting(game, &old)) {
                driver.forget(game)?;
            }
        }
        let key = self.key_of(game);
        self.entries.borrow_mut().insert(key, entry);
        save(&self.entries.borrow())
    }
}

/// Without a general limit of ours, one there is the player's, set in the NVIDIA Control Panel.
fn has_driver_setting(game: &str, entry: &Entry) -> bool {
    entry.limiter != Limiter::Rtss && (game != GLOBAL || entry.settings.fps > 0.0)
}

fn driver_limit(entry: &Entry) -> f64 {
    if entry.limiter == Limiter::Engine { 0.0 } else { entry.settings.fps }
}

/// Keeps a copy of what RTSS has, so that the games are still here the day it is uninstalled.
pub fn mirror(games: impl Iterator<Item = (String, LimitSettings)>) {
    let entries: Entries = games.map(|(name, settings)| (name, Entry { settings: LimitSettings { latency_cut: 0, is_relieving_gpu: false, ..settings }, limiter: Limiter::Rtss })).collect();
    let old = load();
    if entries != old {
        forget_driver_limits(&old);
        // Only a copy: the limits themselves are safe in RTSS.
        let _ = save(&entries);
    }
}

/// RTSS came back, and two limiters in the same game interfere with each other.
fn forget_driver_limits(old: &Entries) {
    let limited: Vec<&String> = old.iter().filter(|(game, entry)| has_driver_setting(game, entry)).map(|(game, _)| game).collect();
    if let Some(driver) = (!limited.is_empty()).then(Driver::open).flatten() {
        for game in limited {
            // One that fails is still visible in the NVIDIA Control Panel.
            let _ = driver.forget(game);
        }
    }
}

fn no_limit() -> LimitSettings {
    LimitSettings { fps: 0.0, mode: LimiterMode::FrontEdgeSync, latency_cut: 0, is_relieving_gpu: false }
}

fn path() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("FrameTempo").join("games.txt")
}

fn load() -> Entries {
    String::from_utf8_lossy(&fs::read(path()).unwrap_or_default()).lines().filter_map(parse).collect()
}

/// In two steps, because half a file would lose games.
fn save(entries: &Entries) -> Result<()> {
    let text: String = entries.iter().map(|(game, entry)| line(game, entry)).collect();
    let (path, draft) = (path(), path().with_extension("new"));
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&draft, text))
        .and_then(|()| fs::rename(&draft, &path))
        .map_err(|error| Error(format!("Could not save the games: {error}")))
}

/// "game.exe|240|precise|engine"
fn line(game: &str, entry: &Entry) -> String {
    let mode = if entry.settings.mode == LimiterMode::Async { "async" } else { "precise" };
    let limiter = LIMITERS.iter().find(|(limiter, _)| *limiter == entry.limiter).map_or("rtss", |(_, name)| name);
    format!("{game}|{}|{mode}|{limiter}\n", entry.settings.fps)
}

fn parse(line: &str) -> Option<(String, Entry)> {
    let mut parts = line.trim_end().split('|');
    let (game, fps, mode, limiter) = (parts.next()?, parts.next()?.parse().ok()?, parts.next()?, parts.next()?);
    let limiter = LIMITERS.iter().find(|(_, name)| *name == limiter).map_or(Limiter::Rtss, |(limiter, _)| *limiter);
    let mode = if mode == "async" { LimiterMode::Async } else { LimiterMode::FrontEdgeSync };
    Some((game.to_owned(), Entry { settings: LimitSettings { fps, mode, ..no_limit() }, limiter }))
}
