//! The program's state and what each user action does to it. Nothing here opens modal windows.

use crate::controls::Controls;
use crate::frame::resize;
use crate::icons::{Icons, load_logo};
use crate::layout::{self, Content, ICON, LOGO, Layout};
use crate::live::{LiveGame, SharedMemory};
use crate::paint::{Theme, invalidate};
use crate::profiles::GLOBAL;
use crate::queues::Queues;
use crate::readings::Readings;
use crate::routes::Routes;
use crate::settings::{LimitSettings, LimiterMode, RememberedLimits};
use crate::slider::SliderRange;
use crate::store::{Outside, Store};
use crate::tuning::AutoTuner;
use crate::win::{Error, Result};
use std::rc::Rc;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

mod latency;
mod limiter;
mod rows;

/// Desktop programs also show up in RTSS, at a few FPS.
const SLOWEST_GAME_FPS: f64 = 15.0;

pub const MODES: [(LimiterMode, &str, &str); 4] = [
    (LimiterMode::FrontEdgeSync, "Precise", "Every frame on time"),
    (LimiterMode::Async, "Async", "Lowest latency, uneven frames"),
    (LimiterMode::BackEdgeSync, "Back edge", "Try it if Precise stutters"),
    (LimiterMode::Reflex, "Reflex", "For games that support NVIDIA Reflex"),
];

pub struct Game {
    pub name: String,
    pub settings: LimitSettings,
    pub live: Option<Readings>,
}

impl Game {
    pub fn is_global(&self) -> bool {
        self.name == GLOBAL
    }

    pub fn title(&self) -> &str {
        if self.is_global() {
            return "All other games";
        }
        // Unreal's suffix repeats across many games and only takes space from the name.
        [".exe", "-Win64-Shipping", "-WinGDK-Shipping"].iter().fold(&self.name, |name, suffix| without_suffix(name, suffix))
    }
}

pub enum NoticeAction {
    None,
    Dismiss,
    UndoRemoval { game: String, backup: Vec<u8> },
}

pub struct Notice {
    pub text: String,
    pub action: NoticeAction,
}

impl NoticeAction {
    pub fn label(&self) -> &'static str {
        match self {
            Self::None => "",
            Self::Dismiss => "Got it",
            Self::UndoRemoval { .. } => "Undo",
        }
    }
}

pub struct App {
    window: HWND,
    controls: Controls,
    theme: Rc<Theme>,
    store: Option<Store>,
    memory: Option<SharedMemory>,
    tuner: AutoTuner,
    routes: Routes,
    queues: Queues,
    remembered: RememberedLimits,
    refresh_rate: f64,
    games: Vec<Game>,
    icons: Icons,
    logo: HICON,
    range: SliderRange,
    drag: Option<rows::Drag>,
    selected: usize,
    first_row: usize,
    /// The row holding a number that is not valid.
    failed_row: Option<usize>,
    pub layout: Layout,
    pub notice: Option<Notice>,
}

impl App {
    pub fn new(window: HWND, controls: Controls, theme: Rc<Theme>, refresh_rate: f64) -> Self {
        Self {
            logo: load_logo(theme.pixels(LOGO)),
            icons: Icons::new(theme.pixels(ICON)),
            range: SliderRange::reaching(refresh_rate),
            drag: None,
            window,
            controls,
            theme,
            store: None,
            memory: None,
            tuner: AutoTuner::new(),
            routes: Routes::load(),
            queues: Queues::default(),
            remembered: RememberedLimits::load(),
            refresh_rate,
            games: Vec::new(),
            selected: 0,
            first_row: 0,
            failed_row: None,
            layout: Layout::default(),
            notice: None,
        }
    }

    pub fn connect(&mut self) {
        match Store::open() {
            Ok(store) => self.store = Some(store),
            Err(error) => return self.show_notice(&error.to_string(), NoticeAction::None),
        }
        self.reload(GLOBAL);
        self.select(0);
        self.upgrade_outdated_profiles();
        self.recover_taken_games();
        self.check_games();
        if crate::win::is_process_running("framepacer.exe") {
            self.show_notice("Close framepacer. Two limiters in the same game interfere with each other.", NoticeAction::Dismiss);
        }
    }

    pub fn is_connected(&self) -> bool {
        !self.games.is_empty()
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn selected_game(&self) -> &Game {
        &self.games[self.selected]
    }

    pub fn logo(&self) -> HICON {
        self.logo
    }

    /// The numbers of the selected game or, if it is closed, of another one that is open.
    pub fn live_numbers(&self) -> Option<&str> {
        let selected = self.games.get(self.selected).and_then(|game| game.live.as_ref());
        selected.or_else(|| self.games.iter().find_map(|game| game.live.as_ref())).map(|live| live.numbers.as_str())
    }

    pub fn focus_selected(&self) {
        self.controls.focus_row(self.selected);
    }

    // ---------- list ----------

    /// Rereads the profiles from disk, since RTSS itself can change them too.
    pub fn reload_from_disk(&mut self) {
        if self.is_connected() && self.drag.is_none() && !self.is_editing() {
            let selected = self.selected_game().name.clone();
            self.reload(&selected);
            self.apply_to_engines();
        }
    }

    fn reload(&mut self, select: &str) {
        match self.read_games() {
            Ok(games) => self.games = games,
            Err(error) => return self.report(&error),
        }
        self.selected = self.find(select).unwrap_or(0);
        for game in &self.games {
            self.icons.load(&game.name);
        }
        let titles: Vec<&str> = self.games.iter().map(Game::title).collect();
        self.controls.name_rows(&titles);
        self.failed_row = None;
        self.scroll_to_selected();
        self.show_settings();
        self.show_live_stats();
    }

    fn read_games(&self) -> Result<Vec<Game>> {
        let Some(store) = &self.store else { return Ok(Vec::new()) };
        let mut names = store.list_games()?;
        names.push(GLOBAL.to_owned());
        let games = names.into_iter().map(|name| Ok(Game { settings: store.read(&name)?, name, live: None })).collect::<Result<Vec<Game>>>()?;
        if store.rtss().is_some() {
            crate::alone::mirror(games.iter().map(|game| (game.name.clone(), game.settings)));
        }
        Ok(games)
    }

    pub fn select(&mut self, index: usize) {
        if index >= self.games.len() || index == self.selected {
            return;
        }
        self.controls.invalidate_row(self.selected);
        self.selected = index;
        self.controls.invalidate_row(index);
        self.scroll_to_selected();
        self.show_mode();
        self.relayout();
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.games.iter().position(|game| game.name.eq_ignore_ascii_case(name))
    }

    /// The open games not on the list yet, fastest first. Paths, or just names when RTSS is the one that knows them.
    pub fn running_candidates(&self) -> Vec<String> {
        if self.outside() != Outside::Rtss {
            let mut paths = crate::programs::open_programs();
            paths.retain(|path| self.find(path.rsplit('\\').next().unwrap_or_default()).is_none());
            return paths;
        }
        let mut games = self.live_games();
        games.retain(|game| game.fps >= SLOWEST_GAME_FPS && self.find(&game.executable).is_none());
        games.sort_by(|a, b| b.fps.total_cmp(&a.fps));
        let mut names: Vec<String> = Vec::new();
        for game in games {
            if !names.contains(&game.executable) {
                names.push(game.executable);
            }
        }
        names
    }

    /// `chosen` is a file path or just the name of an open game.
    pub fn add_game(&mut self, chosen: &str) {
        let name = chosen.rsplit('\\').next().unwrap_or_default();
        self.icons.learn(chosen);
        if self.find(name).is_none() {
            let added = self.create_profile(name);
            if let Err(error) = added {
                return self.report(&error);
            }
        }
        self.reload(name);
        self.check_games();
    }

    fn create_profile(&mut self, name: &str) -> Result<()> {
        let Some(store) = &self.store else { return Ok(()) };
        let current = store.read(name)?.fps;
        let fps = if current > 0.0 { current } else { self.last_limit_of(name) };
        store.write(name, &LimitSettings { fps, mode: LimiterMode::FrontEdgeSync, latency_cut: 0, is_relieving_gpu: false })
    }

    pub fn remove_selected(&mut self) {
        let Some(store) = &self.store else { return };
        let game = self.selected_game();
        if game.is_global() {
            return;
        }
        let (name, title) = (game.name.clone(), game.title().to_owned());
        match store.delete(&name) {
            Ok(backup) => {
                self.leave_engine(&name);
                self.reload(GLOBAL);
                self.shorten_queues();
                self.focus_selected();
                let text = format!("{title} was removed. It now follows \u{201C}All other games\u{201D}.");
                self.show_notice(&text, NoticeAction::UndoRemoval { game: name, backup });
            }
            Err(error) => self.report(&error),
        }
    }

    // ---------- settings ----------

    fn last_limit_of(&self, game: &str) -> f64 {
        self.remembered.find(game).unwrap_or(self.refresh_rate)
    }

    fn apply(&mut self, settings: LimitSettings) {
        let game = &mut self.games[self.selected];
        if settings != game.settings {
            let Some(store) = &self.store else { return };
            if let Err(error) = store.write(&game.name, &settings) {
                self.show_settings();
                return self.report(&error);
            }
            game.settings = settings;
            let name = game.name.clone();
            self.set_engine_limit(&name, settings);
            self.decide_limiter(&name);
            self.shorten_queues();
            self.explain_delay(&name);
        }
        if settings.fps > 0.0 {
            self.remembered.remember(&self.games[self.selected].name, settings.fps);
        }
        self.failed_row = None;
        self.show_settings();
        self.show_live_stats();
    }

    fn show_settings(&mut self) {
        self.show_limits();
        self.show_mode();
        self.relayout();
    }

    fn show_mode(&self) {
        self.controls.label_mode(&self.mode_label());
    }

    /// Back edge and Reflex are ways RTSS has of limiting.
    pub fn modes(&self) -> &'static [(LimiterMode, &'static str, &'static str)] {
        if self.outside() == Outside::Rtss { &MODES } else { &MODES[..2] }
    }

    pub fn selected_mode(&self) -> &'static str {
        let mode = self.games.get(self.selected).map(|game| game.settings.mode);
        MODES.iter().find(|(other, ..)| Some(*other) == mode).map_or("", |(_, name, _)| name)
    }

    // ---------- live ----------

    fn live_games(&self) -> Vec<LiveGame> {
        self.memory.as_ref().map(SharedMemory::games).unwrap_or_default()
    }

    /// Returns whether a game is live, so the window can choose how often to read.
    pub fn show_live_stats(&mut self) -> bool {
        if !self.is_connected() {
            return false;
        }
        let mut running = self.live_games();
        if running.is_empty() && !self.tuner.is_sampling() {
            // A reopened RTSS creates another mapping with the same name.
            self.memory = SharedMemory::open();
            running = self.live_games();
        }
        running.sort_by(|a, b| b.fps.total_cmp(&a.fps));

        for live in &running {
            if let Some(index) = self.find(&live.executable) {
                self.icons.learn(&live.path);
                self.routes.check_files(&live.executable, Some(&live.path));
                self.icons.load(&self.games[index].name);
            }
        }
        let numbers = self.live_numbers().map(str::to_owned);
        let mut has_engine = false;
        let other = running.iter().find(|live| live.fps >= SLOWEST_GAME_FPS && self.find(&live.executable).is_none());
        for (index, game) in self.games.iter_mut().enumerate() {
            let live = if game.is_global() { other } else { running.iter().find(|live| live.executable.eq_ignore_ascii_case(&game.name)) };
            let inside = self.routes.engine_of(&game.name).and_then(|engine| Readings::from_engine(&engine.stats()));
            has_engine |= inside.is_some();
            let live = inside.or_else(|| live.map(|live| Readings::new(&game.settings, live)));
            // In a steady game the numbers barely change, and redrawing the same ones would take CPU from it.
            let has_moved = live.as_ref().map(|live| &live.recent_fps) != game.live.as_ref().map(|live| &live.recent_fps);
            game.live = live;
            if has_moved {
                self.controls.invalidate_row(index);
            }
        }
        if self.live_numbers() != numbers.as_deref() {
            invalidate(self.window, Some(self.layout.caption.to_pixels(self.theme.scale)));
        }
        has_engine || !running.is_empty()
    }

    // ---------- notices and layout ----------

    fn report(&mut self, error: &Error) {
        self.show_notice(&error.to_string(), NoticeAction::Dismiss);
    }

    fn show_notice(&mut self, text: &str, action: NoticeAction) {
        self.controls.label_notice_action(action.label());
        self.notice = Some(Notice { text: text.to_owned(), action });
        self.relayout();
    }

    pub fn act_on_notice(&mut self) {
        let Some(notice) = self.notice.take() else { return };
        match notice.action {
            NoticeAction::UndoRemoval { game, backup } => {
                let restored = self.store.as_ref().map_or(Ok(()), |store| store.restore(&game, &backup));
                match restored {
                    Ok(()) => {
                        self.reload(&game);
                        // The backup may come from when the outside limiter was kept out.
                        self.keep_outside_out(&game, false);
                        self.check_games();
                    }
                    Err(error) => self.report(&error),
                }
            }
            NoticeAction::None | NoticeAction::Dismiss => {}
        }
        self.relayout();
    }

    pub fn change_theme(&mut self, theme: Rc<Theme>) {
        self.logo = load_logo(theme.pixels(LOGO));
        self.icons.change_size(theme.pixels(ICON));
        for game in &self.games {
            self.icons.load(&game.name);
        }
        self.theme = theme;
        if self.is_connected() {
            self.show_limits();
        }
    }

    /// Lays everything out again and fits the window height to the content.
    pub fn relayout(&mut self) {
        self.arrange();
        resize(self.window, self.layout.height, self.theme.scale);
        invalidate(self.window, None);
    }

    fn arrange(&mut self) {
        let mode = self.mode_label();
        let content = Content {
            row_count: self.games.len(),
            first_row: self.first_row,
            mode: &mode,
            notice: self.notice.as_ref().map(|notice| layout::Notice { text: &notice.text, action: notice.action.label() }),
        };
        self.layout = Layout::new(&self.theme, &content);
        self.controls.arrange(&self.layout, &self.theme);
    }
}

fn without_suffix<'a>(name: &'a str, suffix: &str) -> &'a str {
    match name.len().checked_sub(suffix.len()).and_then(|end| name.split_at_checked(end)) {
        Some((start, end)) if !start.is_empty() && end.eq_ignore_ascii_case(suffix) => start,
        _ => name,
    }
}

fn format_fps(fps: f64) -> String {
    let text = format!("{fps:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
