//! O estado do programa e o que cada ação do usuário faz com ele. Nada aqui abre janelas modais.

use crate::controls::Controls;
use crate::dial::DialRange;
use crate::icons::Icons;
use crate::installation::Installation;
use crate::layout::{Content, ICON, Layout};
use crate::live::{LiveGame, SharedMemory};
use crate::paint::{Theme, invalidate};
use crate::profiles::{GLOBAL, Profiles};
use crate::readings::Readings;
use crate::settings::{LimitSettings, LimiterMode, RememberedLimits};
use crate::tuning::AutoTuner;
use crate::win::{Error, Result};
use std::rc::Rc;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

mod turning;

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
    games: Vec<Game>,
    icons: Icons,
    dial_range: DialRange,
    /// O limite enquanto o mostrador gira: cada gravação custa um quadro lento ao jogo, então só a última conta.
    turning: Option<f64>,
    selected: usize,
    pub hovered_row: Option<usize>,
    pub layout: Layout,
    pub readings: Readings,
    has_fps_error: bool,
    pub notice: Option<Notice>,
}

impl App {
    pub fn new(window: HWND, controls: Controls, theme: Rc<Theme>, refresh_rate: f64) -> Self {
        Self {
            icons: Icons::new(icon_pixels(&theme)),
            dial_range: DialRange::for_refresh_rate(refresh_rate),
            turning: None,
            window,
            controls,
            theme,
            profiles: None,
            memory: None,
            tuner: AutoTuner::new(),
            remembered: RememberedLimits::load(),
            refresh_rate,
            games: Vec::new(),
            selected: 0,
            hovered_row: None,
            layout: Layout::default(),
            readings: Readings::default(),
            has_fps_error: false,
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

    pub fn games(&self) -> &[Game] {
        &self.games
    }

    pub fn icon_of(&self, game: &Game) -> Option<HICON> {
        self.icons.find(&game.name)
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
        for game in &self.games {
            self.icons.load(&game.name);
        }
        let titles: Vec<&str> = self.games.iter().map(Game::title).collect();
        self.controls.fill_list(&titles, self.selected);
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

    pub fn select_row(&mut self, row: usize) {
        if row >= self.games.len() {
            return;
        }
        self.selected = row;
        self.readings = Readings::default();
        self.show_settings();
        self.show_live_stats();
    }

    pub fn hover_row(&mut self, row: Option<usize>) {
        if self.hovered_row != row {
            self.hovered_row = row;
            let game = row.and_then(|row| self.games.get(row));
            self.controls.show_game_tip(&game.map_or_else(String::new, |game| format!("{}, {}", game.title(), game.summary())));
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

    /// `chosen` é o caminho de um arquivo ou só o nome de um jogo aberto.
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
                let text = format!("{title} was removed. It now follows the \u{201C}All games\u{201D} limit.");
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
                self.has_fps_error = true;
                invalidate(self.controls.dial, None);
            }
        }
    }

    fn show_settings(&mut self) {
        let game = self.selected_game();
        let is_limited = game.settings.fps > 0.0;
        let fps = if is_limited { game.settings.fps } else { self.last_limit_of(&game.name) };
        let mode = MODES.iter().position(|(mode, ..)| *mode == game.settings.mode);
        self.controls.show_settings(is_limited, &format_fps(fps), mode);
        self.controls.show_on_dial(self.dial_range, fps);
        self.turning = None;
        self.has_fps_error = false;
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

        for live in &running {
            if let Some(index) = self.find(&live.executable) {
                self.icons.learn(&live.path);
                self.icons.load(&self.games[index].name);
            }
        }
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
        let readings = Readings::new(selected, live);
        // Num jogo estável os números quase não mudam, e redesenhar os mesmos gastaria CPU dele.
        if readings != self.readings {
            self.readings = readings;
            self.invalidate_live();
        }
        if was_live != is_live {
            self.relayout();
        }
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
        self.invalidate_live();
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
        self.icons.change_size(icon_pixels(&theme));
        for game in &self.games {
            self.icons.load(&game.name);
        }
        self.theme = theme;
    }

    pub fn relayout(&mut self) {
        let is_connected = self.is_connected();
        let content = Content {
            is_connected,
            title: if is_connected { self.selected_game().title() } else { "" },
            mode_count: MODES.len(),
            notice: self.notice.as_ref().map(|notice| notice.action.label()),
        };
        self.layout = Layout::new(&self.theme, &content);
        let is_removable = is_connected && !self.selected_game().is_global();
        let is_limited = is_connected && self.selected_game().settings.fps > 0.0;
        self.controls.mark_add(is_connected && self.games.len() == 1);
        self.controls.arrange(&self.layout, &self.theme, is_connected, is_limited, is_removable, self.readings.is_live);
        invalidate(self.window, None);
    }

    fn invalidate_live(&self) {
        invalidate(self.window, Some(self.layout.side.to_pixels(self.theme.scale)));
        invalidate(self.controls.dial, None);
    }
}

fn icon_pixels(theme: &Theme) -> i32 {
    (ICON * theme.scale).round() as i32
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

fn format_fps(fps: f64) -> String {
    let text = format!("{fps:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
