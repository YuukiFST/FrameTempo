//! What dragging, typing and scrolling do to the game rows.

use super::{App, MODES, format_fps};
use crate::controls::OFF;
use crate::layout::VISIBLE_ROWS;
use crate::paint::{Painter, Rect};
use crate::settings::{LimitSettings, LimiterMode};
use crate::slider::{SliderFace, SliderRange, draw_slider};

const MINIMUM_FPS: f64 = 1.0;
const MAXIMUM_FPS: f64 = 1000.0;
/// Less than this is a shaky click, not a drag.
const DRAG_THRESHOLD: f32 = 3.0;

/// The limit while the row is dragged: each write costs the game one slow frame, so only the last one counts.
#[derive(Clone, Copy)]
pub struct Drag {
    /// Where the drag started, in DIPs; `None` from the keyboard.
    from: Option<f32>,
    fps: Option<f64>,
}

impl App {
    pub fn draw_row(&self, p: &Painter, area: Rect, index: usize, shows_focus: bool) {
        let Some(game) = self.games.get(index) else { return };
        draw_slider(p, area, &SliderFace {
            range: self.range,
            fps: self.shown_fps(index),
            title: game.title(),
            icon: self.icons.find(&game.name),
            is_global: game.is_global(),
            recent_fps: game.live.as_ref().map_or(&[], |live| &live.recent_fps),
            has_error: self.failed_row == Some(index),
            is_selected: index == self.selected,
            shows_focus,
        });
    }

    fn shown_fps(&self, index: usize) -> f64 {
        let dragged = self.drag.filter(|_| index == self.selected).and_then(|drag| drag.fps);
        dragged.unwrap_or(self.games[index].settings.fps)
    }

    pub fn press_row(&mut self, index: usize, x: i32) {
        self.select(index);
        self.drag = Some(Drag { from: Some(x as f32 / self.theme.scale), fps: None });
    }

    pub fn drag_row(&mut self, x: i32) {
        let x = x as f32 / self.theme.scale;
        let Some(Drag { from: Some(from), fps }) = self.drag else { return };
        if fps.is_some() || (x - from).abs() > DRAG_THRESHOLD {
            self.drag_to(Some(from), self.range.fps_at(x));
        }
    }

    pub fn drag_row_by_keyboard(&mut self, index: usize) {
        self.select(index);
        self.drag_to(None, self.controls.slider_fps(index));
    }

    pub fn release_row(&mut self) {
        if let Some(fps) = self.drag.take().and_then(|drag| drag.fps) {
            self.apply_fps(fps);
        }
    }

    /// Async in a game that never had a limit is just the RTSS default, not a user choice.
    fn apply_fps(&mut self, fps: f64) {
        let settings = self.selected_game().settings;
        let mode = if settings.fps <= 0.0 && settings.mode == LimiterMode::Async { LimiterMode::FrontEdgeSync } else { settings.mode };
        self.apply(LimitSettings { mode, ..settings }.with_fps(fps));
    }

    fn drag_to(&mut self, from: Option<f32>, fps: f64) {
        self.drag = Some(Drag { from, fps: Some(fps) });
        // Unlike the others, the engine changes its limit without a slow frame, so the player feels it while dragging.
        let name = self.selected_game().name.clone();
        self.set_engine_limit(&name, LimitSettings { fps, ..self.selected_game().settings });
        self.failed_row = None;
        self.show_limit(self.selected);
        self.arrange();
    }

    /// The typed number; empty, 0 or "Off" removes the limit.
    pub fn commit_number(&mut self, index: usize) {
        if index >= self.games.len() {
            return;
        }
        match parse_fps(&self.controls.number_text(index)) {
            Some(fps) => {
                self.select(index);
                self.apply_fps(fps);
            }
            None => {
                self.failed_row = Some(index);
                self.controls.invalidate_row(index);
            }
        }
    }

    pub(super) fn show_limits(&mut self) {
        let fastest = self.games.iter().map(|game| game.settings.fps).fold(self.refresh_rate, f64::max);
        self.range = SliderRange::reaching(fastest);
        for index in 0..self.games.len() {
            self.show_limit(index);
        }
    }

    fn show_limit(&self, index: usize) {
        let fps = self.shown_fps(index);
        let text = if fps > 0.0 { format_fps(fps) } else { OFF.to_owned() };
        self.controls.show_limit(index, self.range, fps, &text, &self.theme);
    }

    pub fn is_editing(&self) -> bool {
        (0..self.games.len()).any(|index| self.controls.is_editing(index))
    }

    pub fn scroll(&mut self, rows: isize) {
        let last = self.games.len().saturating_sub(VISIBLE_ROWS);
        let first = self.first_row.saturating_add_signed(rows).min(last);
        if first != self.first_row {
            self.first_row = first;
            self.relayout();
        }
    }

    pub(super) fn scroll_to_selected(&mut self) {
        let last = self.games.len().saturating_sub(VISIBLE_ROWS);
        self.first_row = self.first_row.clamp((self.selected + 1).saturating_sub(VISIBLE_ROWS), self.selected).min(last);
    }

    pub fn choose_mode(&mut self, index: usize) {
        self.apply(LimitSettings { mode: MODES[index].0, is_relieving_gpu: false, ..self.selected_game().settings });
    }
}

/// Accepts a comma or a dot and up to three decimals, as RTSS stores them.
fn parse_fps(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() || text.eq_ignore_ascii_case(OFF) {
        return Some(0.0);
    }
    if !text.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let fps: f64 = text.parse().ok()?;
    (fps == 0.0 || (MINIMUM_FPS..=MAXIMUM_FPS).contains(&fps)).then(|| (fps * 1000.0).round() / 1000.0)
}
