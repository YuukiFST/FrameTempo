//! Which limiter each game uses: our own engine inside it or, from outside, RTSS or the graphics driver, and what the player said about it.
//!
//! RTSS and the driver decide what to do with a game when it opens, so the choice holds until it closes and the two never share one.

use crate::anticheat::{self, Verdict};
use crate::engine::{self, Engine};
use crate::live::SharedMemory;
use crate::win::{Error, Handle, from_wide};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject};

/// What the player chose for a game. Only the verdict `Unknown` listens to `Confirmed`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Choice {
    #[default]
    Automatic,
    /// The player says that the game has no anticheat.
    Confirmed,
    /// RTSS or the graphics driver, whichever this PC has.
    Outside,
    /// The engine never saw a frame of it: a graphics API it does not know.
    Unsupported,
}

const CHOICES: [(Choice, &str); 4] = [(Choice::Automatic, "auto"), (Choice::Confirmed, "confirmed"), (Choice::Outside, "rtss"), (Choice::Unsupported, "unsupported")];

#[derive(Clone, Default)]
struct Known {
    choice: Choice,
    /// Since when we keep the outside limiter out of the game, as a Windows file time. Survives a crash, so that the next start
    /// can undo it. A game opened before it already has that limiter.
    taken_since: Option<u64>,
    path: String,
}

/// Why a game is limited from outside, or that it is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Engine,
    /// Allowed, but the open game started with the other limiter.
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
    Files { game: String, path: String, verdict: Verdict },
    Entered { game: String, process_id: u32, process: Handle },
    Refused { game: String, verdict: Verdict, error: Option<Error> },
}

struct Running {
    game: String,
    process_id: u32,
    process: Handle,
    /// When it started to be expected to show frames.
    since: Instant,
    engine: Option<Engine>,
}

impl Running {
    fn new(game: String, process_id: u32, process: Handle) -> Self {
        Self { game, process_id, process, since: Instant::now(), engine: None }
    }

    fn last_frame(&self) -> u64 {
        self.engine.as_ref().map_or(0, Engine::last_frame)
    }
}

pub struct Routes {
    file: PathBuf,
    /// Without the library every game is limited from outside.
    has_library: bool,
    known: BTreeMap<String, Known>,
    verdicts: BTreeMap<String, Verdict>,
    /// The path being checked for each game.
    checking: BTreeMap<String, String>,
    running: Vec<Running>,
    /// Processes already looked at, whatever came of it, with the time they started: Windows reuses the ids.
    seen: Vec<(u32, u64)>,
    /// The process in `seen` that is still in the foreground, so that it is not opened again on every call.
    settled: u32,
    answers: (Sender<Answer>, Receiver<Answer>),
}

/// Something the window has to act on.
pub enum Event {
    /// The verdict or the choice changed, and with it what the game's profile has to say.
    Decided(String),
    Attached(String),
    /// The engine did not enter a game that the outside limiter was kept out of.
    Refused(String, Option<Error>),
}

impl Routes {
    pub fn load() -> Self {
        let file = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("FrameTempo").join("engine.txt");
        let known = String::from_utf8_lossy(&fs::read(&file).unwrap_or_default()).lines().filter_map(parse).collect();
        Self {
            file,
            has_library: engine::library().is_file(),
            known,
            verdicts: BTreeMap::new(),
            checking: BTreeMap::new(),
            running: Vec::new(),
            seen: Vec::new(),
            settled: 0,
            answers: channel(),
        }
    }

    pub fn route(&self, game: &str) -> Route {
        let key = game.to_lowercase();
        let choice = self.choice(game);
        match (self.verdicts.get(&key), choice) {
            (None, _) => Route::Pending,
            (Some(&Verdict::Protected(name)), _) => Route::Protected(name),
            (Some(&Verdict::Doubt(reason)), _) => Route::Doubt(reason),
            _ if !self.has_library => Route::Doubt("FrameTempoEngine64.dll is missing"),
            (_, Choice::Outside) => Route::Chosen,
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
        self.taken_since(game).is_some()
    }

    fn taken_since(&self, game: &str) -> Option<u64> {
        self.known.get(&game.to_lowercase())?.taken_since
    }

    pub fn set_taken(&mut self, game: &str, is_taken: bool) {
        self.edit(game, |known| known.taken_since = is_taken.then(now));
    }

    pub fn taken(&self) -> Vec<String> {
        self.known.iter().filter(|(_, known)| known.taken_since.is_some()).map(|(game, _)| game.clone()).collect()
    }

    pub fn is_checking(&self, game: &str) -> bool {
        self.checking.contains_key(&game.to_lowercase())
    }

    /// Checks a game not checked yet. `guess` only counts when the path from last time is gone: other programs share names.
    pub fn check_files(&mut self, game: &str, guess: Option<&str>) {
        let key = game.to_lowercase();
        if self.verdicts.contains_key(&key) || self.checking.contains_key(&key) {
            return;
        }
        let known = self.known.get(&key).map(|known| known.path.clone()).unwrap_or_default();
        let path = guess.filter(|_| !Path::new(&known).is_file()).map_or(known, str::to_owned);
        self.check_path(game, &path);
    }

    /// Checks the files in the background, since a large folder takes a while. Another path is another game: neither the
    /// verdict nor the player's word on the last one applies to it.
    fn check_path(&mut self, game: &str, path: &str) {
        let key = game.to_lowercase();
        let known = self.known.get(&key).map(|known| known.path.clone()).unwrap_or_default();
        let is_same = path.to_lowercase() == known.to_lowercase();
        if !Path::new(path).is_absolute() || (is_same && (self.verdicts.contains_key(&key) || self.checking.contains_key(&key))) {
            return;
        }
        if !is_same {
            self.verdicts.remove(&key);
            self.edit(game, |known| {
                path.clone_into(&mut known.path);
                if known.choice == Choice::Confirmed {
                    known.choice = Choice::Automatic;
                }
            });
        }
        self.checking.insert(key, path.to_owned());
        let (sender, game, path) = (self.answers.0.clone(), game.to_owned(), path.to_owned());
        std::thread::spawn(move || {
            let verdict = if engine::is_64_bit(Path::new(&path)) { anticheat::inspect(&path, None) } else { Verdict::Doubt("It is not a 64-bit game") };
            // Fails only when the window is already closed.
            let _ = sender.send(Answer::Files { game, path, verdict });
        });
    }

    /// The engines of every open copy of a game.
    pub fn engines_of(&self, game: &str) -> impl Iterator<Item = &Engine> {
        self.running.iter().filter(move |running| running.game.eq_ignore_ascii_case(game)).filter_map(|running| running.engine.as_ref())
    }

    /// The engine of the copy that last showed a frame.
    pub fn engine_of(&self, game: &str) -> Option<&Engine> {
        self.engines_of(game).max_by_key(|engine| engine.last_frame())
    }

    /// Puts the engine in the game that is in the foreground, once it is allowed to have one. `find` returns the name
    /// of a game on the list.
    pub fn follow(&mut self, foreground: u32, find: impl Fn(&str) -> Option<String>) -> Vec<Event> {
        let mut events = self.take_answers();
        self.running.retain(|running| is_open(&running.process));
        for running in &mut self.running {
            if running.engine.is_none() {
                running.engine = Engine::open(running.process_id);
                if running.engine.is_some() {
                    events.push(Event::Attached(running.game.clone()));
                }
            }
            // A minimized game may show no frames, which says nothing about the engine.
            if running.process_id != foreground {
                running.since = Instant::now();
            }
        }
        if foreground == 0 || self.running.iter().any(|running| running.process_id == foreground) {
            self.settled = 0;
            return events;
        }
        // A game put back on the list, or whose first frame took too long, returns to its engine.
        let has_frames = Engine::open(foreground).is_some_and(|engine| engine.last_frame() != 0);
        if foreground == self.settled && !has_frames {
            return events;
        }
        let Some((process, path, started)) = open(foreground) else { return events };
        let is_seen = self.seen.contains(&(foreground, started));
        let game = find(path.rsplit('\\').next().unwrap_or_default()).filter(|_| !is_seen || has_frames);
        let Some(game) = game else {
            self.see(foreground, started);
            return events;
        };
        self.check_path(&game, &path);
        // An engine from before FrameTempo was reopened. One of another version is left alone.
        if Engine::is_inside(foreground) {
            if Engine::open(foreground).is_some() {
                if has_frames && self.choice(&game) == Choice::Unsupported {
                    self.choose(&game, Choice::Automatic);
                    events.push(Event::Decided(game.clone()));
                }
                self.running.push(Running::new(game, foreground, process));
            }
            return events;
        }
        let route = self.route(&game);
        if route == Route::Pending {
            return events;
        }
        self.see(foreground, started);
        // One opened before that already has the other limiter.
        if self.taken_since(&game).is_some_and(|since| started >= since) {
            if route == Route::Engine {
                self.enter(game, foreground, process, path);
            } else {
                events.push(Event::Refused(game, None));
            }
        }
        events
    }

    /// Checks the open game and puts the engine in it, in the background.
    fn enter(&self, game: String, process_id: u32, process: Handle, path: String) {
        /// A game that just opened is still loading libraries, an anticheat's among them.
        const OPENING: Duration = Duration::from_secs(3);
        let (sender, is_confirmed) = (self.answers.0.clone(), self.choice(&game) == Choice::Confirmed);
        std::thread::spawn(move || {
            std::thread::sleep(OPENING);
            // Before the anticheat check, so that nothing comes between it and the entrance.
            if SharedMemory::open().is_some_and(|memory| memory.games().iter().any(|game| game.process_id == process_id)) {
                return;
            }
            // `process` stays open meanwhile, so the id cannot pass to another program.
            let verdict = anticheat::inspect(&path, Some(process_id));
            let is_allowed = verdict == Verdict::Clean || (verdict == Verdict::Unknown && is_confirmed);
            let result = if is_allowed { Engine::inject(process_id, &engine::library()).map_err(|error| (Verdict::Doubt("The engine couldn't enter it"), Some(error))) } else { Err((verdict, None)) };
            // A launcher that already closed says nothing about the game it opened.
            if !is_open(&process) {
                return;
            }
            let _ = sender.send(match result {
                Ok(()) => Answer::Entered { game, process_id, process },
                Err((verdict, error)) => Answer::Refused { game, verdict, error },
            });
        });
    }

    /// The open games whose engine has not seen a frame in all this time, in any copy.
    pub fn silent(&self) -> Vec<String> {
        const PATIENCE: Duration = Duration::from_secs(20);
        let has_frames = |game: &str| self.engine_of(game).is_some_and(|engine| engine.last_frame() != 0);
        self.running.iter().filter(|running| running.since.elapsed() > PATIENCE && running.last_frame() == 0 && !has_frames(&running.game)).map(|running| running.game.clone()).collect()
    }

    pub fn detach(&mut self, game: &str) {
        self.running.retain(|running| !running.game.eq_ignore_ascii_case(game));
    }

    fn take_answers(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Ok(answer) = self.answers.1.try_recv() {
            match answer {
                Answer::Files { game, path, verdict } => {
                    let key = game.to_lowercase();
                    // The game was seen in another folder while this one was checked.
                    if self.checking.get(&key) == Some(&path) {
                        self.checking.remove(&key);
                        self.verdicts.insert(key, verdict);
                        events.push(Event::Decided(game));
                    }
                }
                Answer::Entered { game, process_id, process } => self.running.push(Running::new(game, process_id, process)),
                Answer::Refused { game, verdict, error } => {
                    self.verdicts.insert(game.to_lowercase(), verdict);
                    events.push(Event::Refused(game, error));
                }
            }
        }
        events
    }

    fn see(&mut self, process_id: u32, started: u64) {
        const REMEMBERED: usize = 64;
        self.settled = process_id;
        if self.seen.contains(&(process_id, started)) {
            return;
        }
        if self.seen.len() == REMEMBERED {
            self.seen.remove(0);
        }
        self.seen.push((process_id, started));
    }

    /// Losing this file only means checking again, so a failed write does not interrupt the player.
    fn edit(&mut self, game: &str, change: impl FnOnce(&mut Known)) {
        change(self.known.entry(game.to_lowercase()).or_default());
        let text: String = self
            .known
            .iter()
            .map(|(game, known)| {
                let choice = CHOICES.iter().find(|(choice, _)| *choice == known.choice).map_or("auto", |(_, name)| name);
                let taken = known.taken_since.map_or("rtss".to_owned(), |since| since.to_string());
                format!("{game}|{choice}|{taken}|{}\n", known.path)
            })
            .collect();
        if let Some(directory) = self.file.parent() {
            let _ = fs::create_dir_all(directory);
        }
        // In two steps, because half a file would lose which games RTSS was kept out of.
        let draft = self.file.with_extension("new");
        if fs::write(&draft, text).is_ok() {
            let _ = fs::rename(&draft, &self.file);
        }
    }
}

fn parse(line: &str) -> Option<(String, Known)> {
    let mut parts = line.splitn(4, '|');
    let (game, choice, taken, path) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    // A damaged word must not lose that RTSS was kept out of the game.
    let choice = CHOICES.iter().find(|(_, name)| *name == choice).map_or(Choice::Automatic, |(choice, _)| *choice);
    let taken_since = (taken != "rtss").then(|| taken.parse().unwrap_or(0));
    Some((game.to_owned(), Known { choice, taken_since, path: path.to_owned() }))
}

/// The process, the path of its executable and when it started, with the least access that gives them.
fn open(process_id: u32) -> Option<(Handle, String, u64)> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    let (mut started, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
    let [ended, kernel, user] = &mut other;
    // SAFETY: `length` is the size of `path`, and every output lives until its call ends.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, process_id);
        if process.is_null() {
            return None;
        }
        let process = Handle(process);
        let is_read = QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) != 0
            && GetProcessTimes(process.0, &mut started, ended, kernel, user) != 0;
        is_read.then(|| (process, from_wide(&path), ticks(started)))
    }
}

/// On the clock Windows dates processes with.
fn now() -> u64 {
    let mut time = FILETIME::default();
    // SAFETY: `time` lives until the call ends.
    unsafe { GetSystemTimeAsFileTime(&mut time) };
    ticks(time)
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn is_open(process: &Handle) -> bool {
    // SAFETY: the handle is open and allows waiting.
    unsafe { WaitForSingleObject(process.0, 0) != 0 }
}
