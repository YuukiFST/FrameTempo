//! Keeps each game on the limiter that suits it, our engine or RTSS, and says which one it is.

use super::{App, NoticeAction};
use crate::routes::{Choice, Event, Route};
use crate::settings::LimiterMode;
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
    /// Everything FrameTempo kept RTSS out of goes back to it, so that no game is left without a limiter.
    pub fn let_rtss_in_everywhere(&mut self) {
        for game in self.routes.taken() {
            self.keep_rtss_out(&game, false);
        }
    }

    /// After a crash RTSS is still out of the games the engine took. They stay that way until their check ends, because one
    /// opened meanwhile has no limiter and the engine can still enter it.
    pub(super) fn recover_taken_games(&mut self) {
        // Without the list there is no telling which games are gone.
        if self.games.is_empty() {
            return;
        }
        for game in self.routes.taken() {
            if self.find(&game).is_none() {
                self.routes.set_taken(&game, false);
            } else if let Some(Err(error)) = self.profiles.as_ref().map(|profiles| profiles.let_rtss_in(&game, false)) {
                self.report(&error);
            }
        }
    }

    /// Brings the engines and RTSS up to date with profiles that changed outside FrameTempo.
    pub(super) fn apply_to_engines(&mut self) {
        let games: Vec<(String, f64)> = self.games.iter().filter(|game| !game.is_global()).map(|game| (game.name.clone(), game.settings.fps)).collect();
        for (name, fps) in games {
            self.set_engine_limit(&name, fps);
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
    }

    /// The engine only does what Precise does; the other modes belong to RTSS.
    pub(super) fn decide_limiter(&mut self, game: &str) {
        let Some(index) = self.find(game).filter(|&index| !self.games[index].is_global()) else { return };
        let is_taken = self.routes.is_taken(game);
        // While the game is checked again, nothing changes.
        let is_allowed = self.routes.route(game) == Route::Engine || (is_taken && self.routes.is_checking(game));
        let wants_engine = self.games[index].settings.mode == LimiterMode::FrontEdgeSync && is_allowed;
        if wants_engine != is_taken {
            self.keep_rtss_out(game, wants_engine);
        }
    }

    pub(super) fn keep_rtss_out(&mut self, game: &str, is_out: bool) {
        let Some(profiles) = &self.profiles else { return };
        // Noted before the profile changes and forgotten after, so that a crash in between can still be undone.
        if is_out {
            self.routes.set_taken(game, true);
        }
        // The profile of a removed game is not recreated only to let RTSS in.
        if self.games.iter().any(|other| other.name.eq_ignore_ascii_case(game))
            && let Err(error) = profiles.let_rtss_in(game, !is_out)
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
        // RTSS stays out of the open game, so the engine applies the limit of all other games in its place.
        let fps = self.games.iter().find(|game| game.is_global()).map_or(0.0, |global| global.settings.fps);
        self.set_engine_limit(game, fps);
        self.routes.detach(game);
        self.routes.set_taken(game, false);
    }

    pub(super) fn set_engine_limit(&self, game: &str, fps: f64) {
        for engine in self.routes.engines_of(game) {
            engine.limit(fps, false);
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
                    let fps = self.find(&game).map_or(0.0, |index| self.games[index].settings.fps);
                    self.set_engine_limit(&game, fps);
                }
                Event::Refused(game, error) => {
                    self.decide_limiter(&game);
                    let reason = error.map_or_else(|| "FrameTempo's engine stayed out of the game.".to_owned(), |error| error.to_string());
                    let title = self.title_of(&game);
                    self.show_notice(&format!("{reason} Restart {title} to limit it through RTSS."), NoticeAction::Dismiss);
                }
            }
            self.show_mode();
            self.relayout();
        }
        for game in self.routes.silent() {
            self.routes.choose(&game, Choice::Unsupported);
            self.routes.detach(&game);
            self.decide_limiter(&game);
            self.show_mode();
            let title = self.title_of(&game);
            self.show_notice(&format!("FrameTempo's engine can't follow {title}. Restart the game to limit it through RTSS."), NoticeAction::Dismiss);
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
        let is_precise = self.games[self.selected].settings.mode == LimiterMode::FrontEdgeSync;
        match self.selected_route() {
            _ if has_engine && !is_precise => format!("{mode} once it reopens"),
            Some(Route::Engine) if is_precise => format!("{mode}, own engine"),
            _ if has_engine => format!("{mode}, own engine"),
            _ => format!("{mode}, RTSS"),
        }
    }

    /// `None` for the row of all other games, which are always on RTSS.
    pub fn limiter_menu(&self) -> Option<LimiterMenu> {
        const USE_ENGINE: LimiterAction = LimiterAction { label: "Use FrameTempo's engine", choice: Choice::Automatic };
        let on_rtss = |reason: &str| format!("On RTSS: {reason}");
        let (status, action) = match self.selected_route()? {
            Route::Engine => ("On FrameTempo's engine".to_owned(), Some(LimiterAction { label: "Use RTSS instead", choice: Choice::Rtss })),
            Route::EngineNextTime => (on_rtss("the engine starts when the game reopens"), Some(LimiterAction { label: "Stay on RTSS", choice: Choice::Rtss })),
            Route::Protected(anticheat) => (on_rtss(&format!("the game uses {anticheat}")), None),
            Route::Doubt(reason) => (on_rtss(&lowercase_first(reason)), None),
            Route::Unknown => (on_rtss("it may have an anticheat"), Some(LimiterAction { label: "It has no anticheat\u{2026}", choice: Choice::Confirmed })),
            Route::Chosen => (on_rtss("you chose it"), Some(USE_ENGINE)),
            Route::Unsupported => (on_rtss("the engine can't follow this game"), Some(LimiterAction { label: "Try the engine again", ..USE_ENGINE })),
            Route::Pending => (on_rtss("open the game once to check it"), None),
        };
        Some(LimiterMenu { status, action })
    }

    pub fn choose_limiter(&mut self, choice: Choice) {
        let game = self.selected_game();
        let (name, is_open) = (game.name.clone(), game.live.is_some());
        self.routes.choose(&name, choice);
        self.decide_limiter(&name);
        self.show_mode();
        if is_open {
            self.show_notice("The change applies when the game reopens.", NoticeAction::Dismiss);
        }
        self.relayout();
    }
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
