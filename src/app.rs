//! O estado do programa e o que cada ação do usuário faz com ele. Nada aqui abre janelas modais.

use crate::controls::Controls;
use crate::installation::Installation;
use crate::layout::{Content, Layout};
use crate::live::{LiveGame, SharedMemory};
use crate::paint::{Theme, invalidate};
use crate::profiles::{GLOBAL, Profiles};
use crate::readings::Readings;
use crate::settings::{LimitSettings, LimiterMode, RememberedLimits};
use crate::tuning::AutoTuner;
use crate::win::{Error, Result};
use std::rc::Rc;
use windows_sys::Win32::Foundation::HWND;

const MINIMUM_FPS: f64 = 1.0;
const MAXIMUM_FPS: f64 = 1000.0;
/// Programas de desktop também aparecem no RTSS, a poucos FPS.
const SLOWEST_GAME_FPS: f64 = 15.0;

pub const MODES: [(LimiterMode, &str, &str); 4] = [
    (LimiterMode::FrontEdgeSync, "Precise", "Every frame on time. Latency tunes itself while you play."),
    (LimiterMode::Async, "Async", "Lowest latency, but uneven frame times. RTSS default."),
    (LimiterMode::BackEdgeSync, "Back edge", "Similar to Async. Try it if Precise stutters in a game."),
    (LimiterMode::Reflex, "Reflex", "Limits through NVIDIA Reflex, in games that support it."),
];

pub struct Game {
    pub name: String,
    pub settings: LimitSettings,
    pub is_running: bool,
}

impl Game {
    pub fn is_global(&self) -> bool {
        self.name == GLOBAL
    }

    pub fn title(&self) -> &str {
        if self.is_global() {
            return "All games";
        }
        // O sufixo da Unreal se repete em muitos jogos e só toma o espaço do nome.
        [".exe", "-Win64-Shipping", "-WinGDK-Shipping"].iter().fold(&self.name, |name, suffix| without_suffix(name, suffix))
    }

    pub fn summary(&self) -> String {
        if self.settings.fps > 0.0 { format!("{} FPS", format_fps(self.settings.fps)) } else { "No limit".to_owned() }
    }
}

pub enum NoticeAction {
    None,
    Dismiss,
    DownloadRtss,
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
            Self::DownloadRtss => "Download RTSS",
            Self::UndoRemoval { .. } => "Undo",
        }
    }
}

pub struct App {
    window: HWND,
    controls: Controls,
    theme: Rc<Theme>,
    profiles: Option<Profiles>,
    memory: Option<SharedMemory>,
    tuner: AutoTuner,
    remembered: RememberedLimits,
    refresh_rate: f64,
    presets: Vec<f64>,
    games: Vec<Game>,
    /// Índices de `games` que passam pelo filtro, na ordem da lista.
    rows: Vec<usize>,
    selected: usize,
    pub hovered_row: Option<usize>,
    pub layout: Layout,
    pub readings: Readings,
    pub fps_error: Option<String>,
    pub notice: Option<Notice>,
}

impl App {
    pub fn new(window: HWND, controls: Controls, theme: Rc<Theme>, presets: Vec<f64>, refresh_rate: f64) -> Self {
        Self {
            window,
            controls,
            theme,
            profiles: None,
            memory: None,
            tuner: AutoTuner::new(),
            remembered: RememberedLimits::load(),
            refresh_rate,
            presets,
            games: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            hovered_row: None,
            layout: Layout::default(),
            readings: Readings::default(),
            fps_error: None,
            notice: None,
        }
    }

    pub fn connect(&mut self) {
        let Some(installation) = Installation::find() else {
            self.show_notice("Install RivaTuner Statistics Server, then reopen FrameTempo. It does the actual limiting.", NoticeAction::DownloadRtss);
            return;
        };
        match Profiles::open(&installation) {
            Ok(profiles) => self.profiles = Some(profiles),
            Err(error) => return self.show_notice(&error.to_string(), NoticeAction::None),
        }
        installation.start_if_closed();
        self.reload(GLOBAL);
        if crate::win::is_process_running("framepacer.exe") {
            self.show_notice("Close framepacer. Two limiters in the same game interfere with each other.", NoticeAction::Dismiss);
        }
    }

    pub fn is_connected(&self) -> bool {
        !self.games.is_empty()
    }

    pub fn list(&self) -> HWND {
        self.controls.games
    }

    pub fn selected_game(&self) -> &Game {
        &self.games[self.selected]
    }

    pub fn game_in_row(&self, row: usize) -> Option<&Game> {
        self.games.get(*self.rows.get(row)?)
    }

    pub fn is_filter_focused(&self) -> bool {
        self.controls.has_focus(self.controls.filter)
    }

    pub fn is_fps_focused(&self) -> bool {
        self.controls.has_focus(self.controls.fps)
    }

    /// O campo desenhado é maior que o controle do Windows dentro dele: um clique na borda também o foca.
    pub fn focus_field_at(&self, x: f32, y: f32) {
        let (x, y) = (x / self.theme.scale, y / self.theme.scale);
        if self.layout.filter.contains(x, y) {
            self.controls.focus(self.controls.filter);
        } else if self.is_connected() && self.selected_game().settings.fps > 0.0 && self.layout.fps.contains(x, y) {
            self.controls.focus(self.controls.fps);
        }
    }

    pub fn mode_description(&self) -> &'static str {
        let mode = self.selected_game().settings.mode;
        MODES.iter().find(|(m, ..)| *m == mode).map_or("", |(_, _, description)| description)
    }

    // ---------- lista ----------

    /// Relê os perfis do disco, já que o próprio RTSS também pode alterá-los.
    pub fn reload_from_disk(&mut self) {
        if self.is_connected() {
            let selected = self.selected_game().name.clone();
            self.reload(&selected);
        }
    }

    fn reload(&mut self, select: &str) {
        match self.read_games() {
            Ok(games) => self.games = games,
            Err(error) => return self.report(&error),
        }
        self.selected = self.find(select).unwrap_or(0);
        self.fill_list();
        self.show_settings();
        self.show_live_stats();
    }

    fn read_games(&self) -> Result<Vec<Game>> {
        let Some(profiles) = &self.profiles else { return Ok(Vec::new()) };
        std::iter::once(GLOBAL.to_owned())
            .chain(profiles.list_games()?)
            .map(|name| Ok(Game { settings: profiles.read(&name)?, name, is_running: false }))
            .collect()
    }

    pub fn fill_list(&mut self) {
        let filter = self.controls.text(self.controls.filter).trim().to_lowercase();
        self.rows = (0..self.games.len()).filter(|&i| self.games[i].title().to_lowercase().contains(&filter)).collect();
        let titles: Vec<&str> = self.rows.iter().map(|&i| self.games[i].title()).collect();
        self.controls.fill_list(&filter, &titles, self.rows.iter().position(|&i| i == self.selected));
    }

    pub fn select_row(&mut self, row: usize) {
        let Some(&index) = self.rows.get(row) else { return };
        self.selected = index;
        self.readings = Readings::default();
        self.show_settings();
        self.show_live_stats();
    }

    pub fn hover_row(&mut self, row: Option<usize>) {
        if self.hovered_row != row {
            self.hovered_row = row;
            invalidate(self.controls.games, None);
        }
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.games.iter().position(|game| game.name.eq_ignore_ascii_case(name))
    }

    /// Os jogos abertos que ainda não estão na lista, do mais rápido ao mais lento.
    pub fn running_candidates(&self) -> Vec<String> {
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

    pub fn add_game(&mut self, name: &str) {
        self.controls.set_text(self.controls.filter, "");
        if self.find(name).is_none() {
            let added = self.create_profile(name);
            if let Err(error) = added {
                return self.report(&error);
            }
        }
        self.reload(name);
    }

    fn create_profile(&mut self, name: &str) -> Result<()> {
        let Some(profiles) = &self.profiles else { return Ok(()) };
        let current = profiles.read(name)?.fps;
        let fps = if current > 0.0 { current } else { self.last_limit_of(name) };
        profiles.write(name, &LimitSettings { fps, mode: LimiterMode::FrontEdgeSync, latency_cut: 0 })
    }

    pub fn remove_selected(&mut self) {
        let Some(profiles) = &self.profiles else { return };
        let game = self.selected_game();
        if game.is_global() {
            return;
        }
        let (name, title) = (game.name.clone(), game.title().to_owned());
        match profiles.delete(&name) {
            Ok(backup) => {
                self.reload(GLOBAL);
                let text = format!("{title} was removed and now follows the \u{201C}All games\u{201D} limit.");
                self.show_notice(&text, NoticeAction::UndoRemoval { game: name, backup });
            }
            Err(error) => self.report(&error),
        }
    }

    // ---------- ajustes ----------

    fn last_limit_of(&self, game: &str) -> f64 {
        self.remembered.find(game).unwrap_or(self.refresh_rate)
    }

    fn apply(&mut self, settings: LimitSettings) {
        let game = &mut self.games[self.selected];
        if settings != game.settings {
            let Some(profiles) = &self.profiles else { return };
            if let Err(error) = profiles.write(&game.name, &settings) {
                self.show_settings();
                return self.report(&error);
            }
            game.settings = settings;
        }
        if settings.fps > 0.0 {
            self.remembered.remember(&self.games[self.selected].name, settings.fps);
        }
        invalidate(self.controls.games, None);
        self.show_settings();
        self.show_live_stats();
    }

    pub fn toggle_limit(&mut self, is_limited: bool) {
        let game = self.selected_game();
        if is_limited != (game.settings.fps > 0.0) {
            let fps = if is_limited { self.last_limit_of(&game.name) } else { 0.0 };
            self.apply(game.settings.with_fps(fps));
        }
    }

    pub fn choose_preset(&mut self, index: usize) {
        self.apply(self.selected_game().settings.with_fps(self.presets[index]));
    }

    pub fn choose_mode(&mut self, index: usize) {
        let settings = self.selected_game().settings;
        if settings.mode != MODES[index].0 {
            self.apply(LimitSettings { mode: MODES[index].0, ..settings });
        }
    }

    pub fn commit_fps(&mut self) {
        if !self.is_connected() || self.selected_game().settings.fps <= 0.0 {
            return;
        }
        let settings = self.selected_game().settings;
        match parse_fps(&self.controls.text(self.controls.fps)) {
            Some(fps) => self.apply(settings.with_fps(fps)),
            None => {
                let current = format_fps(settings.fps);
                self.fps_error = Some(format!("Enter {MINIMUM_FPS} to {MAXIMUM_FPS}. The limit is still {current} FPS."));
                self.relayout();
            }
        }
    }

    fn show_settings(&mut self) {
        let game = self.selected_game();
        let is_limited = game.settings.fps > 0.0;
        let fps = if is_limited { game.settings.fps } else { self.last_limit_of(&game.name) };
        let mode = MODES.iter().position(|(mode, ..)| *mode == game.settings.mode);
        let preset = self.presets.iter().position(|&preset| is_limited && preset == fps);
        self.controls.show_settings(is_limited, &format_fps(fps), preset, mode);
        self.fps_error = None;
        self.relayout();
    }

    // ---------- ao vivo ----------

    fn live_games(&self) -> Vec<LiveGame> {
        self.memory.as_ref().map(SharedMemory::games).unwrap_or_default()
    }

    /// Devolve se há um jogo ao vivo, para a janela escolher o ritmo das leituras.
    pub fn show_live_stats(&mut self) -> bool {
        if !self.is_connected() {
            return false;
        }
        let mut running = self.live_games();
        if running.is_empty() && !self.tuner.is_sampling() {
            // Um RTSS reaberto cria outra memória com o mesmo nome.
            self.memory = SharedMemory::open();
            running = self.live_games();
        }
        running.sort_by(|a, b| b.fps.total_cmp(&a.fps));

        let mut has_changed = false;
        for game in &mut self.games {
            let is_running = !game.is_global() && running.iter().any(|live| live.executable.eq_ignore_ascii_case(&game.name));
            has_changed |= std::mem::replace(&mut game.is_running, is_running) != is_running;
        }
        if has_changed {
            invalidate(self.controls.games, None);
        }

        let selected = self.selected_game();
        let live = if selected.is_global() {
            running.into_iter().find(|live| live.fps >= SLOWEST_GAME_FPS && self.find(&live.executable).is_none())
        } else {
            running.into_iter().find(|live| live.executable.eq_ignore_ascii_case(&selected.name))
        };
        let (was_live, is_live) = (self.readings.is_live, live.is_some());
        self.readings = Readings::new(selected, live, self.readings.work_ms);
        if was_live != is_live {
            self.relayout();
        }
        self.invalidate_editor();
        is_live
    }

    /// Uma leitura do ajuste automático. Devolve se há um jogo em medição, que pede leituras frequentes.
    pub fn tune(&mut self) -> bool {
        let Some(memory) = &self.memory else { return false };
        let games = &self.games;
        let settings_of = |name: &str| games.iter().find(|game| !game.is_global() && game.name.eq_ignore_ascii_case(name)).map(|game| game.settings);
        if let Some((name, latency_cut)) = self.tuner.tick(memory, settings_of) {
            self.apply_latency_cut(&name, latency_cut);
        }
        self.tuner.is_sampling()
    }

    fn apply_latency_cut(&mut self, name: &str, latency_cut: i32) {
        let (Some(index), Some(profiles)) = (self.find(name), &self.profiles) else { return };
        let game = &mut self.games[index];
        match profiles.write_latency_cut(&game.name, latency_cut) {
            Ok(()) => game.settings.latency_cut = latency_cut,
            Err(error) => self.report(&error),
        }
        self.invalidate_editor();
    }

    // ---------- avisos e arranjo ----------

    fn report(&mut self, error: &Error) {
        self.show_notice(&error.to_string(), NoticeAction::Dismiss);
    }

    fn show_notice(&mut self, text: &str, action: NoticeAction) {
        self.controls.set_text(self.controls.notice_action, action.label());
        self.notice = Some(Notice { text: text.to_owned(), action });
        self.relayout();
    }

    pub fn act_on_notice(&mut self) {
        let Some(notice) = self.notice.take() else { return };
        match notice.action {
            NoticeAction::DownloadRtss => {
                crate::installation::open_page("https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/");
                self.notice = Some(notice);
            }
            NoticeAction::UndoRemoval { game, backup } => {
                let restored = self.profiles.as_ref().map_or(Ok(()), |profiles| profiles.restore(&game, &backup));
                match restored {
                    Ok(()) => self.reload(&game),
                    Err(error) => self.report(&error),
                }
            }
            NoticeAction::None | NoticeAction::Dismiss => {}
        }
        self.relayout();
    }

    pub fn change_theme(&mut self, theme: Rc<Theme>) {
        self.controls.change_theme(&theme);
        self.theme = theme;
    }

    pub fn relayout(&mut self) {
        let (width, height) = self.controls.client_size(self.window, self.theme.scale);
        let presets: Vec<String> = self.presets.iter().map(|&fps| format_fps(fps)).collect();
        let is_connected = self.is_connected();
        let content = Content {
            is_connected,
            presets: &presets,
            modes: &MODES.map(|(_, label, _)| label),
            has_fps_error: self.fps_error.is_some(),
            has_timeline: is_connected && self.selected_game().settings.can_cut_latency(),
            notice: self.notice.as_ref().map(|notice| notice.action.label()),
        };
        self.layout = Layout::new(width, height, &self.theme, &content);
        let is_removable = is_connected && !self.selected_game().is_global();
        self.controls.mark_add(is_connected && self.games.len() == 1);
        self.controls.arrange(&self.layout, &self.theme, is_connected, is_removable, self.readings.is_live);
        invalidate(self.window, None);
    }

    fn invalidate_editor(&self) {
        let mut area = self.layout.sidebar.to_pixels(self.theme.scale);
        (area.left, area.right) = (area.right, i32::MAX / 2);
        invalidate(self.window, Some(area));
    }
}

/// Aceita vírgula ou ponto e até três casas, como o RTSS guarda.
fn parse_fps(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    if !text.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let fps: f64 = text.parse().ok()?;
    (MINIMUM_FPS..=MAXIMUM_FPS).contains(&fps).then(|| (fps * 1000.0).round() / 1000.0)
}

fn without_suffix<'a>(name: &'a str, suffix: &str) -> &'a str {
    match name.len().checked_sub(suffix.len()).and_then(|end| name.split_at_checked(end)) {
        Some((start, end)) if !start.is_empty() && end.eq_ignore_ascii_case(suffix) => start,
        _ => name,
    }
}

pub fn format_fps(fps: f64) -> String {
    let text = format!("{fps:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
