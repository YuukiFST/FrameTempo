//! Keeps each game on the limiter that suits it, our engine or the one from outside, and says which one it is.

use super::{App, NoticeAction};
use crate::routes::{Choice, Event, Route};
use crate::settings::{LimitSettings, LimiterMode};
use crate::store::Outside;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// What the mode menu says about the selected game's limiter.
pub struct LimiterMenu {
    pub status: String,
    pub action: Option<LimiterAction>,
}

pub struct LimiterAction {
    pub label: &'static str,
    pub choice: Choice,
}

impl App {
    pub(super) fn outside(&self) -> Outside {
        self.store.as_ref().map_or(Outside::Nothing, |store| store.outside())
    }

    /// Everything FrameTempo kept the outside limiter out of goes back to it, so that no game is left without a limiter.
    pub fn let_outside_in_everywhere(&mut self) {
        for game in self.routes.taken() {
            self.keep_outside_out(&game, false);
        }
    }

    /// After a crash the outside limiter is still out of the games the engine took. They stay that way until their check ends, because one
    /// opened meanwhile has no limiter and the engine can still enter it.
    pub(super) fn recover_taken_games(&mut self) {
        // Without the list there is no telling which games are gone.
        if self.games.is_empty() {
            return;
        }
        self.hand_games_to_driver();
        for game in self.routes.taken() {
            if self.find(&game).is_none() {
                self.routes.set_taken(&game, false);
            } else if let Some(Err(error)) = self.store.as_ref().map(|store| store.let_in(&game, false)) {
                self.report(&error);
            }
        }
    }

    /// The first time without RTSS, the driver knows none of the limits copied from it.
    fn hand_games_to_driver(&mut self) {
        let Some(store) = self.store.as_ref().filter(|store| store.rtss().is_none()) else { return };
        let games = self.games.iter().filter(|game| !self.routes.is_taken(&game.name));
        let failure = games.filter_map(|game| store.let_in(&game.name, true).err()).last();
        if let Some(error) = failure {
            self.report(&error);
        }
    }

    /// Brings the engines and the outside limiter up to date with profiles that changed outside FrameTempo.
    pub(super) fn apply_to_engines(&mut self) {
        let games: Vec<(String, LimitSettings)> = self.games.iter().filter(|game| !game.is_global()).map(|game| (game.name.clone(), game.settings)).collect();
        for (name, settings) in games {
            self.set_engine_limit(&name, settings);
            self.decide_limiter(&name);
        }
    }

    pub(super) fn check_games(&mut self) {
        for game in self.games.iter().filter(|game| !game.is_global()) {
            let path = self.icons.path_of(&game.name).map(|path| path.to_string_lossy().into_owned());
            self.routes.check_files(&game.name, path.as_deref());
        }
        let names: Vec<String> = self.games.iter().filter(|game| !game.is_global()).map(|game| game.name.clone()).collect();
        for name in names {
            self.decide_limiter(&name);
        }
        self.shorten_queues();
    }

    /// Reflex already does it, and our engine does it better.
    pub(super) fn shorten_queues(&mut self) {
        if self.outside() != Outside::Rtss {
            return;
        }
        let games = self.games.iter().filter(|game| !game.is_global());
        self.queues.update(games.map(|game| {
            let is_on_rtss = !self.routes.is_taken(&game.name) && game.settings.fps > 0.0 && game.settings.mode != LimiterMode::Reflex;
            (game.name.clone(), is_on_rtss)
        }));
    }

    /// The engine does Precise and Async; the other modes belong to RTSS.
    pub(super) fn decide_limiter(&mut self, game: &str) {
        let Some(index) = self.find(game).filter(|&index| !self.games[index].is_global()) else { return };
        let is_taken = self.routes.is_taken(game);
        // While the game is checked again, nothing changes.
        let is_allowed = self.routes.route(game) == Route::Engine || (is_taken && self.routes.is_checking(game));
        let wants_engine = is_engine_mode(self.games[index].settings.mode) && is_allowed;
        if wants_engine != is_taken {
            self.keep_outside_out(game, wants_engine);
        }
    }

    pub(super) fn keep_outside_out(&mut self, game: &str, is_out: bool) {
        let Some(store) = &self.store else { return };
        // Noted before the profile changes and forgotten after, so that a crash in between can still be undone.
        if is_out {
            self.routes.set_taken(game, true);
        }
        // The profile of a removed game is not recreated only to let it in.
        if self.games.iter().any(|other| other.name.eq_ignore_ascii_case(game))
            && let Err(error) = store.let_in(game, !is_out)
        {
            if is_out {
                self.routes.set_taken(game, false);
            }
            return self.report(&error);
        }
        if !is_out {
            self.routes.set_taken(game, false);
        }
    }

    pub(super) fn leave_engine(&mut self, game: &str) {
        // The outside limiter stays out of the open game, so the engine applies the limit of all other games in its place.
        if let Some(global) = self.games.iter().find(|game| game.is_global()) {
            self.set_engine_limit(game, global.settings);
        }
        self.routes.detach(game);
        self.routes.set_taken(game, false);
    }

    pub(super) fn set_engine_limit(&self, game: &str, settings: LimitSettings) {
        for engine in self.routes.engines_of(game) {
            engine.limit(settings.fps, settings.mode == LimiterMode::Async);
        }
    }

    pub(super) fn follow_games(&mut self) {
        let foreground = foreground_process_id();
        let names: Vec<String> = self.games.iter().filter(|game| !game.is_global()).map(|game| game.name.clone()).collect();
        let find = |executable: &str| names.iter().find(|name| name.eq_ignore_ascii_case(executable)).cloned();
        for event in self.routes.follow(foreground, find) {
            match event {
                Event::Decided(game) => self.decide_limiter(&game),
                Event::Attached(game) => {
                    if let Some(index) = self.find(&game) {
                        self.set_engine_limit(&game, self.games[index].settings);
                    }
                }
                Event::Refused(game, error) => {
                    self.decide_limiter(&game);
                    let reason = error.map_or_else(|| "FrameTempo's engine stayed out of the game.".to_owned(), |error| error.to_string());
                    let title = self.title_of(&game);
                    let next = self.next_limiter(&title);
                    self.show_notice(&format!("{reason} {next}"), NoticeAction::Dismiss);
                }
            }
            self.shorten_queues();
            self.show_mode();
            self.relayout();
        }
        for game in self.routes.silent() {
            self.routes.choose(&game, Choice::Unsupported);
            self.routes.detach(&game);
            self.decide_limiter(&game);
            self.shorten_queues();
            self.show_mode();
            let title = self.title_of(&game);
            let next = self.next_limiter(&title);
            self.show_notice(&format!("FrameTempo's engine can't follow {title}. {next}"), NoticeAction::Dismiss);
        }
    }

    fn next_limiter(&self, title: &str) -> String {
        match self.outside() {
            Outside::Rtss => format!("Restart {title} to limit it through RTSS."),
            Outside::Driver => format!("Restart {title} to limit it through the NVIDIA driver."),
            Outside::Nothing => "Without RTSS or an NVIDIA card, nothing else can limit it.".to_owned(),
        }
    }

    /// The driver reads its limit when the game opens, so a change in the middle of a match would look broken.
    pub(super) fn explain_delay(&mut self, game: &str) {
        let is_on_driver = self.outside() == Outside::Driver && !self.routes.is_taken(game) && !game.is_empty();
        if is_on_driver && crate::win::is_process_running(game) {
            let title = self.title_of(game);
            self.show_notice(&format!("The NVIDIA driver applies the new limit when {title} reopens."), NoticeAction::Dismiss);
        }
    }

    fn title_of(&self, game: &str) -> String {
        self.find(game).map_or(game, |index| self.games[index].title()).to_owned()
    }

    fn selected_route(&self) -> Option<Route> {
        let game = self.games.get(self.selected).filter(|game| !game.is_global())?;
        let route = self.routes.route(&game.name);
        // An open game keeps the limiter it started with.
        let has_engine = self.routes.engine_of(&game.name).is_some();
        Some(if route == Route::Engine && game.live.is_some() && !has_engine { Route::EngineNextTime } else { route })
    }

    /// "Precise, own engine"
    pub fn mode_label(&self) -> String {
        let mode = self.selected_mode();
        if mode.is_empty() {
            return String::new();
        }
        let has_engine = self.games.get(self.selected).is_some_and(|game| self.routes.engine_of(&game.name).is_some());
        let can_use_engine = is_engine_mode(self.games[self.selected].settings.mode);
        match self.selected_route() {
            _ if has_engine && !can_use_engine => format!("{mode} once it reopens"),
            Some(Route::Engine) if can_use_engine => format!("{mode}, own engine"),
            _ if has_engine => format!("{mode}, own engine"),
            _ => match self.outside() {
                Outside::Rtss => format!("{mode}, RTSS"),
                // It has a single way of limiting, so there is no mode to name.
                Outside::Driver => "NVIDIA driver".to_owned(),
                Outside::Nothing => "Not limited".to_owned(),
            },
        }
    }

    /// `None` for the row of all other games, which the engine never enters.
    pub fn limiter_menu(&self) -> Option<LimiterMenu> {
        const USE_ENGINE: LimiterAction = LimiterAction { label: "Use FrameTempo's engine", choice: Choice::Automatic };
        let outside = self.outside();
        let on_outside = |reason: &str| match outside {
            Outside::Rtss => format!("On RTSS: {reason}"),
            Outside::Driver => format!("On the NVIDIA driver: {reason}"),
            Outside::Nothing => format!("Not limited: {reason}"),
        };
        let (leave, stay) = match outside {
            Outside::Rtss => ("Use RTSS instead", "Stay on RTSS"),
            Outside::Driver => ("Use the NVIDIA driver instead", "Stay on the NVIDIA driver"),
            Outside::Nothing => ("Leave it without a limit", "Leave it without a limit"),
        };
        let (status, action) = match self.selected_route()? {
            Route::Engine => ("On FrameTempo's engine".to_owned(), Some(LimiterAction { label: leave, choice: Choice::Outside })),
            Route::EngineNextTime => (on_outside("the engine starts when the game reopens"), Some(LimiterAction { label: stay, choice: Choice::Outside })),
            Route::Protected(anticheat) => (on_outside(&format!("the game uses {anticheat}")), None),
            Route::Doubt(reason) => (on_outside(&lowercase_first(reason)), None),
            Route::Unknown => (on_outside("it may have an anticheat"), Some(LimiterAction { label: "It has no anticheat\u{2026}", choice: Choice::Confirmed })),
            Route::Chosen => (on_outside("you chose it"), Some(USE_ENGINE)),
            Route::Unsupported => (on_outside("the engine can't follow this game"), Some(LimiterAction { label: "Try the engine again", ..USE_ENGINE })),
            Route::Pending => (on_outside("open the game once to check it"), None),
        };
        Some(LimiterMenu { status, action })
    }

    pub fn choose_limiter(&mut self, choice: Choice) {
        let game = self.selected_game();
        let (name, is_open) = (game.name.clone(), game.live.is_some());
        self.routes.choose(&name, choice);
        self.decide_limiter(&name);
        self.shorten_queues();
        self.show_mode();
        if is_open {
            self.show_notice("The change applies when the game reopens.", NoticeAction::Dismiss);
        }
        self.relayout();
    }
}

fn is_engine_mode(mode: LimiterMode) -> bool {
    matches!(mode, LimiterMode::FrontEdgeSync | LimiterMode::Async)
}

/// The reasons are sentences of their own, except for names such as Vanguard's.
fn lowercase_first(reason: &str) -> String {
    match reason.strip_prefix("It ") {
        Some(rest) => format!("it {rest}"),
        None => reason.to_owned(),
    }
}

fn foreground_process_id() -> u32 {
    let mut process_id = 0;
    // SAFETY: queries the window, without opening the game's process.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process_id) };
    process_id
}
