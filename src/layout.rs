//! Onde fica cada parte da janela, em DIPs. A janela tem tamanho fixo: a faixa dos jogos, o mostrador, os números ao
//! lado dele e os modos embaixo.

use crate::frame::{BUTTONS_LEFT, HEIGHT, WIDTH};
use crate::paint::{Font, Rect, Theme};

const RAIL_WIDTH: f32 = 72.0;
pub const TILE: f32 = 44.0;
pub const ICON: f32 = 32.0;
/// Entre a borda da faixa e o ícone.
pub const TILE_INSET: f32 = (RAIL_WIDTH - TILE) / 2.0;
pub const ROW_HEIGHT: f32 = 56.0;
const LEFT: f32 = 96.0;
const RIGHT: f32 = WIDTH - 24.0;
const BOTTOM: f32 = HEIGHT - 20.0;
const GAP: f32 = 8.0;
pub const DIAL: f32 = 340.0;
const SIDE_LEFT: f32 = 476.0;
const SIDE_TOP: f32 = 76.0;
const READOUT_PITCH: f32 = 68.0;
const NOTICE_HEIGHT: f32 = 132.0;
const BUTTON: f32 = 32.0;
pub const SWITCH: (f32, f32) = (40.0, 22.0);
/// Espaço para o anel de foco não encostar na chave.
pub const SWITCH_MARGIN: f32 = 6.0;

/// O que muda o arranjo.
pub struct Content<'a> {
    pub is_connected: bool,
    pub title: &'a str,
    pub mode_count: usize,
    /// O rótulo do botão do aviso, vazio quando ele não tem botão; `None` sem aviso.
    pub notice: Option<&'a str>,
}

#[derive(Default)]
pub struct Layout {
    pub games: Rect,
    pub add: Rect,
    pub title: Rect,
    pub remove: Rect,
    pub dial: Rect,
    pub toggle: Rect,
    pub side: Rect,
    pub modes: Vec<Rect>,
    pub notice: Rect,
    pub notice_text: Rect,
    pub notice_action: Rect,
}

impl Layout {
    pub fn new(theme: &Theme, content: &Content) -> Self {
        let add = Rect::new(TILE_INSET, BOTTOM - TILE, TILE, TILE);
        let games = Rect::new(0.0, 14.0, RAIL_WIDTH, add.y - GAP - 14.0);

        let title_room = BUTTONS_LEFT - LEFT - 2.0 * GAP - BUTTON;
        let title = Rect::new(LEFT, 16.0, theme.text_width(content.title, Font::Title).ceil().min(title_room), BUTTON);
        let remove = Rect::new(title.right() + GAP, title.y, BUTTON, BUTTON);

        let dial = Rect::new(LEFT, 60.0, DIAL, DIAL);
        let toggle_size = (SWITCH.0 + 2.0 * SWITCH_MARGIN, SWITCH.1 + 2.0 * SWITCH_MARGIN);
        let toggle = Rect::new(dial.x + (DIAL - toggle_size.0) / 2.0, dial.y + DIAL / 2.0 + 112.0, toggle_size.0, toggle_size.1);

        let modes_top = BOTTOM - TILE;
        let mode_width = (RIGHT - LEFT + GAP) / content.mode_count as f32 - GAP;
        let modes = (0..content.mode_count).map(|i| Rect::new(LEFT + (mode_width + GAP) * i as f32, modes_top, mode_width, TILE)).collect();

        let side = Rect::new(SIDE_LEFT, SIDE_TOP, RIGHT - SIDE_LEFT, READOUT_PITCH * 3.0);
        // Sem o RTSS, o aviso é a única coisa a ler.
        let notice = match (content.notice, content.is_connected) {
            (None, _) => Rect::default(),
            (_, true) => Rect::new(SIDE_LEFT, modes_top - 16.0 - NOTICE_HEIGHT, RIGHT - SIDE_LEFT, NOTICE_HEIGHT),
            (_, false) => Rect::new(LEFT, (HEIGHT - NOTICE_HEIGHT) / 2.0, RIGHT - LEFT, NOTICE_HEIGHT),
        };
        let inner = notice.inset(14.0, 12.0);
        let action_width = content.notice.filter(|label| !label.is_empty()).map_or(0.0, |label| theme.text_width(label, Font::Body).ceil() + 24.0);
        let notice_action = Rect::new(inner.x, inner.bottom() - BUTTON, action_width, BUTTON);
        let text_height = if action_width > 0.0 { inner.h - BUTTON - GAP } else { inner.h };
        let notice_text = Rect { h: text_height, ..inner };

        Self { games, add, title, remove, dial, toggle, side, modes, notice, notice_text, notice_action }
    }

    /// O campo do número, no centro do mostrador, sem o vazio que a linha tem embaixo e que cobriria a legenda.
    pub fn fps(&self, line_height: f32) -> Rect {
        let (width, center) = (176.0, self.dial.y + DIAL / 2.0 - 10.0);
        Rect::new(self.dial.x + (DIAL - width) / 2.0, center - line_height / 2.0, width, line_height * 0.9)
    }

    pub fn readout(&self, index: usize) -> Rect {
        Rect::new(self.side.x, self.side.y + READOUT_PITCH * index as f32, self.side.w, READOUT_PITCH - GAP)
    }
}
