//! Which limiter each game uses: our own engine inside it or RTSS from outside, and what the player said about it.
//!
//! RTSS decides whether to enter a game when the game opens, so the choice holds until it closes and the two never share one.

use crate::anticheat::{self, Verdict};
use crate::engine::{self, Engine};
use crate::win::{Error, Handle, from_wide};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject};

/// What the player chose for a game. Only the verdict `Unknown` listens to `Confirmed`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Choice {
    #[default]
    Automatic,
    /// The player says that the game has no anticheat.
    Confirmed,
    Rtss,
    /// The engine never saw a frame of it: a graphics API it does not know.
    Unsupported,
}

const CHOICES: [(Choice, &str); 4] = [(Choice::Automatic, "auto"), (Choice::Confirmed, "confirmed"), (Choice::Rtss, "rtss"), (Choice::Unsupported, "unsupported")];

#[derive(Clone, Default)]
struct Known {
    choice: Choice,
    /// The game's profile has RTSS kept out of it by us. Survives a crash, so that the next start can undo it.
    is_taken: bool,
    path: String,
}

/// Why a game is on RTSS, or that it is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Engine,
    /// Allowed, but the open game started with RTSS.
    EngineNextTime,
    Protected(&'static str),
    Doubt(&'static str),
    /// Nothing says whether the game has an anticheat; the player can.
    Unknown,
    Chosen,
    Unsupported,
    /// Still being checked, or a game whose folder is not known yet.
    Pending,
}

/// What a background check found.
enum Answer {
    Files { game: String, verdict: Verdict },
    Entered { game: String, process_id: u32, result: std::result::Result<(), Verdict>, failure: Option<Error> },
}

struct Running {
    game: String,
    process_id: u32,
    process: Handle,
    since: Instant,
    engine: Option<Engine>,
}

pub struct Routes {
    file: PathBuf,
    known: BTreeMap<String, Known>,
    verdicts: BTreeMap<String, Verdict>,
    running: Vec<Running>,
    /// Open processes already looked at, whatever came of it.
    seen: Vec<u32>,
    answers: (Sender<Answer>, Receiver<Answer>),
}

/// Something the window has to act on.
pub enum Event {
    /// The verdict or the choice changed, and with it what the game's profile has to say.
    Decided(String),
    Attached(String),
    Failed(Error),
}

impl Routes {
    pub fn load() -> Self {
        let file = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("FrameTempo").join("engine.txt");
        let known = fs::read_to_string(&file).unwrap_or_default().lines().filter_map(parse).collect();
        Self { file, known, verdicts: BTreeMap::new(), running: Vec::new(), seen: Vec::new(), answers: channel() }
    }

    pub fn route(&self, game: &str) -> Route {
        let key = game.to_lowercase();
        let choice = self.choice(game);
        match (self.verdicts.get(&key), choice) {
            (None, _) => Route::Pending,
            (Some(&Verdict::Protected(name)), _) => Route::Protected(name),
            (Some(&Verdict::Doubt(reason)), _) => Route::Doubt(reason),
            (_, Choice::Rtss) => Route::Chosen,
            (_, Choice::Unsupported) => Route::Unsupported,
            (Some(Verdict::Unknown), Choice::Automatic) => Route::Unknown,
            (Some(Verdict::Clean | Verdict::Unknown), _) => Route::Engine,
        }
    }

    pub fn choice(&self, game: &str) -> Choice {
        self.known.get(&game.to_lowercase()).map_or(Choice::Automatic, |known| known.choice)
    }

    pub fn choose(&mut self, game: &str, choice: Choice) {
        self.edit(game, |known| known.choice = choice);
    }

    pub fn is_taken(&self, game: &str) -> bool {
        self.known.get(&game.to_lowercase()).is_some_and(|known| known.is_taken)
    }

    pub fn set_taken(&mut self, game: &str, is_taken: bool) {
        self.edit(game, |known| known.is_taken = is_taken);
    }

    pub fn taken(&self) -> Vec<String> {
        self.known.iter().filter(|(_, known)| known.is_taken).map(|(game, _)| game.clone()).collect()
    }

    /// Checks the game's files in the background, since a large folder takes a while. `path` replaces the one from last time.
    pub fn check_files(&mut self, game: &str, path: Option<&str>) {
        let key = game.to_lowercase();
        let known = self.known.get(&key).map(|known| known.path.clone()).unwrap_or_default();
        let path = path.map_or(known.clone(), str::to_owned);
        if !Path::new(&path).is_absolute() || (path == known && self.verdicts.contains_key(&key)) {
            return;
        }
        if path != known {
            self.edit(game, |known| known.path.clone_from(&path));
        }
        let (sender, game) = (self.answers.0.clone(), game.to_owned());
        std::thread::spawn(move || {
            let verdict = if engine::is_64_bit(Path::new(&path)) { anticheat::inspect(&path, None) } else { Verdict::Doubt("It is not a 64-bit game") };
            // Fails only when the window is already closed.
            let _ = sender.send(Answer::Files { game, verdict });
        });
    }

    /// The engine of an open game.
    pub fn engine_of(&self, game: &str) -> Option<&Engine> {
        self.running.iter().find(|running| running.game.eq_ignore_ascii_case(game))?.engine.as_ref()
    }

    /// Puts the engine in the game that is in the foreground, once it is allowed to have one. `find` returns the name
    /// of a game on the list, and `is_in_rtss` whether RTSS is already in a process.
    pub fn follow(&mut self, foreground: u32, find: impl Fn(&str) -> Option<String>, is_in_rtss: impl Fn(u32) -> bool) -> Vec<Event> {
        /// A game that just opened is still loading libraries, an anticheat's among them.
        const OPENING: Duration = Duration::from_secs(3);
        let mut events = self.take_answers();
        self.running.retain(|running| is_open(&running.process));
        for running in self.running.iter_mut().filter(|running| running.engine.is_none()) {
            running.engine = Engine::open(running.process_id);
            if running.engine.is_some() {
                events.push(Event::Attached(running.game.clone()));
            }
        }
        if foreground == 0 || self.seen.contains(&foreground) || self.running.iter().any(|running| running.process_id == foreground) {
            return events;
        }
        let Some((process, path)) = open(foreground) else { return events };
        let Some(game) = find(path.rsplit('\\').next().unwrap_or_default()) else {
            self.see(foreground);
            return events;
        };
        self.check_files(&game, Some(&path));
        // An engine from before FrameTempo was reopened.
        if Engine::open(foreground).is_some() {
            self.running.push(Running { game, process_id: foreground, process, since: Instant::now(), engine: None });
            return events;
        }
        if self.route(&game) == Route::Pending {
            return events;
        }
        if self.route(&game) != Route::Engine || !self.is_taken(&game) || is_in_rtss(foreground) {
            self.see(foreground);
            return events;
        }
        self.see(foreground);
        let (sender, is_confirmed) = (self.answers.0.clone(), self.choice(&game) == Choice::Confirmed);
        std::thread::spawn(move || {
            std::thread::sleep(OPENING);
            // `process` stays open meanwhile, so the id cannot pass to another program.
            let verdict = anticheat::inspect(&path, Some(foreground));
            let is_allowed = verdict == Verdict::Clean || (verdict == Verdict::Unknown && is_confirmed);
            let failure = is_allowed.then(|| Engine::inject(foreground, &engine::library())).and_then(std::result::Result::err);
            let result = if is_allowed { Ok(()) } else { Err(verdict) };
            drop(process);
            let _ = sender.send(Answer::Entered { game, process_id: foreground, result, failure });
        });
        events
    }

    /// The open games whose engine has not seen a frame in all this time.
    pub fn silent(&self) -> Vec<String> {
        const PATIENCE: Duration = Duration::from_secs(20);
        self.running.iter().filter(|running| running.since.elapsed() > PATIENCE && running.engine.as_ref().is_none_or(|engine| engine.stats().frames == 0)).map(|running| running.game.clone()).collect()
    }

    pub fn detach(&mut self, game: &str) {
        self.running.retain(|running| !running.game.eq_ignore_ascii_case(game));
    }

    fn take_answers(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Ok(answer) = self.answers.1.try_recv() {
            match answer {
                Answer::Files { game, verdict } => {
                    self.verdicts.insert(game.to_lowercase(), verdict);
                    events.push(Event::Decided(game));
                }
                Answer::Entered { game, result: Err(verdict), .. } => {
                    self.verdicts.insert(game.to_lowercase(), verdict);
                    events.push(Event::Decided(game));
                }
                Answer::Entered { failure: Some(error), .. } => events.push(Event::Failed(error)),
                Answer::Entered { game, process_id, .. } => {
                    if let Some((process, _)) = open(process_id) {
                        self.running.push(Running { game, process_id, process, since: Instant::now(), engine: None });
                    }
                }
            }
        }
        events
    }

    fn see(&mut self, process_id: u32) {
        const REMEMBERED: usize = 64;
        if self.seen.len() == REMEMBERED {
            self.seen.remove(0);
        }
        self.seen.push(process_id);
    }

    /// Losing this file only means checking again, so a failed write does not interrupt the player.
    fn edit(&mut self, game: &str, change: impl FnOnce(&mut Known)) {
        change(self.known.entry(game.to_lowercase()).or_default());
        let text: String = self
            .known
            .iter()
            .map(|(game, known)| {
                let choice = CHOICES.iter().find(|(choice, _)| *choice == known.choice).map_or("auto", |(_, name)| name);
                format!("{game}|{choice}|{}|{}\n", if known.is_taken { "engine" } else { "rtss" }, known.path)
            })
            .collect();
        if let Some(directory) = self.file.parent() {
            let _ = fs::create_dir_all(directory);
        }
        let _ = fs::write(&self.file, text);
    }
}

fn parse(line: &str) -> Option<(String, Known)> {
    let mut parts = line.splitn(4, '|');
    let (game, choice, taken, path) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let choice = CHOICES.iter().find(|(_, name)| *name == choice)?.0;
    Some((game.to_owned(), Known { choice, is_taken: taken == "engine", path: path.to_owned() }))
}

/// The process and the path of its executable, with the least access that gives them.
fn open(process_id: u32) -> Option<(Handle, String)> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: `length` is the size of `path`, and both live until the call ends.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, process_id);
        if process.is_null() {
            return None;
        }
        let process = Handle(process);
        (QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) != 0).then(|| (process, from_wide(&path)))
    }
}

fn is_open(process: &Handle) -> bool {
    // SAFETY: the handle is open and allows waiting.
    unsafe { WaitForSingleObject(process.0, 0) != 0 }
}
