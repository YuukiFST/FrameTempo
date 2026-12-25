//! Onde fica cada parte da janela, em DIPs.

use crate::paint::{Font, Rect, Theme};

const SIDEBAR_WIDTH: f32 = 270.0;
const ROW: f32 = 32.0;
const GAP: f32 = 8.0;
const EDGE: f32 = 12.0;
const EDITOR_EDGE: f32 = 20.0;

/// O que muda o arranjo além do tamanho da janela.
pub struct Content<'a> {
    pub presets: &'a [String],
    pub modes: &'a [&'a str],
    pub has_fps_error: bool,
    pub has_timeline: bool,
    /// O rótulo do botão do aviso, vazio quando ele não tem botão; `None` sem aviso.
    pub notice: Option<&'a str>,
}

#[derive(Default)]
pub struct Layout {
    pub sidebar: Rect,
    pub filter: Rect,
    pub games: Rect,
    pub add: Rect,
    pub running: Rect,
    pub title: Rect,
    pub state: Rect,
    pub remove: Rect,
    pub toggle: Rect,
    pub fps: Rect,
    pub presets: Vec<Rect>,
    pub fps_error: Rect,
    pub mode_group: Rect,
    pub modes: Vec<Rect>,
    pub mode_text: Rect,
    pub readouts: Rect,
    pub timeline: Rect,
    pub graph_label: Rect,
    pub graph: Rect,
    pub notice: Rect,
    pub notice_action: Rect,
}

impl Layout {
    pub fn new(width: f32, height: f32, theme: &Theme, content: &Content) -> Self {
        let running_width = 106.0;
        let sidebar = Rect::new(0.0, 0.0, SIDEBAR_WIDTH, height);
        let filter = Rect::new(EDGE, EDGE, SIDEBAR_WIDTH - 2.0 * EDGE, ROW);
        let add = Rect::new(EDGE, height - EDGE - ROW, filter.w - GAP - running_width, ROW);
        let games = Rect::new(EDGE, filter.bottom() + GAP, filter.w, add.y - filter.bottom() - 2.0 * GAP);

        let left = SIDEBAR_WIDTH + EDITOR_EDGE;
        let wide = width - EDITOR_EDGE - left;
        let remove = Rect::new(left + wide - 74.0, EDGE, 74.0, ROW);
        let title = Rect::new(left, EDGE, wide - 90.0, 28.0);
        let state = Rect::new(left, title.bottom(), wide - 90.0, 18.0);

        let toggle = Rect::new(left, state.bottom() + EDGE, 50.0 + theme.text_width("Limit FPS", Font::Body), ROW);
        let fps = Rect::new(toggle.right() + 10.0, toggle.y, 72.0, ROW);
        let presets = row(fps.right() + GAP, toggle.y, ROW, GAP, theme, content.presets.iter().map(String::as_str));
        let fps_error = Rect::new(left, toggle.bottom() + 4.0, wide, 18.0);

        let modes_top = if content.has_fps_error { fps_error.bottom() } else { toggle.bottom() } + GAP;
        let modes = row(left + 2.0, modes_top + 2.0, 28.0, 0.0, theme, content.modes.iter().copied());
        let modes_right = modes.last().map_or(left, Rect::right);
        let mode_group = Rect::new(left, modes_top, modes_right + 2.0 - left, ROW);
        let mode_text = Rect::new(left, mode_group.bottom() + 6.0, wide, 18.0);
        let readouts = Rect::new(left, mode_text.bottom() + 14.0, wide, 74.0);
        let timeline = Rect::new(left, readouts.bottom() + 16.0, wide, 68.0);

        let notice_height = if content.notice.is_some() { 48.0 } else { 0.0 };
        let notice = Rect::new(left, height - 16.0 - notice_height, wide, notice_height);
        let action_width = content.notice.filter(|label| !label.is_empty()).map_or(0.0, |label| theme.text_width(label, Font::Body) + 24.0);
        let notice_action = Rect::new(notice.right() - 12.0 - action_width, notice.y + 8.0, action_width, ROW);

        let graph_top = if content.has_timeline { timeline.bottom() } else { readouts.bottom() } + 16.0;
        let graph_label = Rect::new(left, graph_top, wide, 18.0);
        let graph_bottom = if content.notice.is_some() { notice.y - EDGE } else { height - 16.0 };
        let graph = Rect::new(left, graph_label.bottom() + 6.0, wide, (graph_bottom - graph_label.bottom() - 6.0).max(0.0));

        Self {
            sidebar,
            filter,
            games,
            add,
            running: Rect::new(add.right() + GAP, add.y, running_width, ROW),
            title,
            state,
            remove,
            toggle,
            fps,
            presets,
            fps_error,
            mode_group,
            modes,
            mode_text,
            readouts,
            timeline,
            graph_label,
            graph,
            notice,
            notice_action,
        }
    }

    pub fn readout(&self, index: usize) -> Rect {
        let inner = self.readouts.inset(16.0, 10.0);
        let width = inner.w / 4.0;
        Rect::new(inner.x + width * index as f32, inner.y, width, inner.h)
    }
}

/// Botões lado a lado, cada um com a largura do próprio texto.
fn row<'a>(left: f32, top: f32, height: f32, gap: f32, theme: &Theme, labels: impl Iterator<Item = &'a str>) -> Vec<Rect> {
    let mut x = left;
    labels
        .map(|label| {
            let area = Rect::new(x, top, theme.text_width(label, Font::Body).ceil() + 24.0, height);
            x = area.right() + gap;
            area
        })
        .collect()
}
