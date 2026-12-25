//! O que girar o mostrador faz com o limite.

use super::{App, format_fps};
use crate::dial::{DialFace, is_on_ring};
use crate::layout::DIAL;
use crate::paint::{DANGER, MUTED};

impl App {
    pub fn dial_face(&self, shows_focus: bool) -> DialFace<'static> {
        let limit = self.turning.or(Some(self.selected_game().settings.fps)).filter(|&fps| fps > 0.0);
        let (caption, caption_color) = match limit {
            Some(_) if self.has_fps_error => ("Enter 1 to 1000", DANGER),
            Some(_) => ("FPS limit", MUTED),
            None => ("Turn the ring to set a limit", MUTED),
        };
        DialFace { range: self.dial_range, limit, live_fps: self.readings.live_fps, caption, caption_color, shows_focus }
    }

    /// Devolve se o ponto, em pixels do mostrador, começou um arrasto. No centro, o clique vai para o número.
    pub fn press_dial(&mut self, x: f32, y: f32) -> bool {
        let (x, y) = self.relative_to_center(x, y);
        if is_on_ring(x, y) {
            self.turn_to(self.dial_range.fps_at(x, y, None));
            return true;
        }
        if self.selected_game().settings.fps > 0.0 {
            self.controls.focus(self.controls.fps);
        }
        false
    }

    pub fn drag_dial(&mut self, x: f32, y: f32) {
        let (x, y) = self.relative_to_center(x, y);
        self.turn_to(self.dial_range.fps_at(x, y, self.turning));
    }

    pub fn turn_dial_by_keyboard(&mut self) {
        self.turn_to(self.controls.dial_position());
    }

    pub fn release_dial(&mut self) {
        if let Some(fps) = self.turning.take() {
            self.apply(self.selected_game().settings.with_fps(fps));
        }
    }

    fn relative_to_center(&self, x: f32, y: f32) -> (f32, f32) {
        (x / self.theme.scale - DIAL / 2.0, y / self.theme.scale - DIAL / 2.0)
    }

    fn turn_to(&mut self, fps: f64) {
        if self.turning == Some(fps) {
            return;
        }
        self.turning = Some(fps);
        self.has_fps_error = false;
        self.controls.set_text(self.controls.fps, &format_fps(fps));
        self.controls.place_limit(&self.layout, &self.theme, true);
        self.controls.show_on_dial(self.dial_range, fps);
    }

    pub fn fit_limit(&self) {
        self.controls.place_limit(&self.layout, &self.theme, self.is_connected() && self.selected_game().settings.fps > 0.0);
    }
}
