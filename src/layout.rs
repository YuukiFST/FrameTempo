//! Onde fica cada parte da janela, em DIPs. A janela tem tamanho fixo: os jogos na barra lateral e, ao lado, o nome do
//! jogo, o mostrador, os números ao vivo e os modos, um embaixo do outro sobre as mesmas duas margens.

use crate::frame::{BUTTONS_LEFT, HEIGHT, WIDTH};
use crate::paint::{Font, Rect, Theme};

const SIDEBAR_WIDTH: f32 = 256.0;
const SIDEBAR_INSET: f32 = 12.0;
pub const ROW_HEIGHT: f32 = 58.0;
/// O espaço entre uma linha e a próxima.
pub const ROW_GAP: f32 = 2.0;
pub const TILE: f32 = 36.0;
pub const ICON: f32 = 28.0;
pub const LOGO: f32 = 24.0;
const LEFT: f32 = SIDEBAR_WIDTH + 32.0;
const RIGHT: f32 = WIDTH - 32.0;
const BOTTOM: f32 = HEIGHT - 24.0;
const GAP: f32 = 8.0;
pub const DIAL: f32 = 360.0;
const DIAL_TOP: f32 = 92.0;
const BIG_BUTTON: f32 = 44.0;
const BUTTON: f32 = 32.0;
/// Entre a borda do grupo de modos e cada modo.
const GROUP_INSET: f32 = 4.0;
const NOTICE_HEIGHT: f32 = 128.0;
const LIVE_HEIGHT: f32 = 44.0;
const READOUT_WIDTH: f32 = 104.0;
pub const SWITCH: (f32, f32) = (48.0, 28.0);
/// Espaço para o anel de foco não encostar na chave.
pub const SWITCH_MARGIN: f32 = 5.0;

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
    pub sidebar: Rect,
    pub logo: Rect,
    pub games: Rect,
    pub add: Rect,
    pub title: Rect,
    pub state: Rect,
    pub remove: Rect,
    pub toggle: Rect,
    pub dial: Rect,
    pub live: Rect,
    pub frames: Rect,
    pub mode_group: Rect,
    pub modes: Vec<Rect>,
    pub notice: Rect,
    pub notice_text: Rect,
    pub notice_action: Rect,
}

impl Layout {
    pub fn new(theme: &Theme, content: &Content) -> Self {
        let sidebar = Rect::new(0.0, 0.0, SIDEBAR_WIDTH, HEIGHT);
        let row_width = SIDEBAR_WIDTH - 2.0 * SIDEBAR_INSET;
        let logo = Rect::new(SIDEBAR_INSET + 8.0, 16.0, LOGO, LOGO);
        let add = Rect::new(SIDEBAR_INSET, HEIGHT - SIDEBAR_INSET - BIG_BUTTON, row_width, BIG_BUTTON);

        // Sem o RTSS, o aviso é a única coisa a ler e ocupa o lugar do mostrador.
        let notice = match (content.notice, content.is_connected) {
            (None, _) => Rect::default(),
            (_, true) => Rect::new(SIDEBAR_INSET, add.y - GAP - NOTICE_HEIGHT, row_width, NOTICE_HEIGHT),
            (_, false) => Rect::new(LEFT, (HEIGHT - NOTICE_HEIGHT) / 2.0, RIGHT - LEFT, NOTICE_HEIGHT),
        };
        let inner = notice.inset(14.0, 12.0);
        let action_width = content.notice.filter(|label| !label.is_empty()).map_or(0.0, |label| theme.text_width(label, Font::Body).ceil() + 24.0);
        let notice_action = Rect::new(inner.x, inner.bottom() - BUTTON, action_width, BUTTON);
        let text_height = if action_width > 0.0 { inner.h - BUTTON - GAP } else { inner.h };
        let notice_text = Rect { h: text_height, ..inner };

        let games_top = logo.bottom() + 16.0;
        let games_bottom = if content.notice.is_some() && content.is_connected { notice.y } else { add.y } - GAP;
        let games = Rect::new(SIDEBAR_INSET, games_top, row_width, games_bottom - games_top);

        let switch_size = (SWITCH.0 + 2.0 * SWITCH_MARGIN, SWITCH.1 + 2.0 * SWITCH_MARGIN);
        let toggle = Rect::new(RIGHT + SWITCH_MARGIN - switch_size.0, 48.0, switch_size.0, switch_size.1);
        let title_room = toggle.x.min(BUTTONS_LEFT) - LEFT - 2.0 * GAP - BUTTON;
        let title = Rect::new(LEFT, 38.0, theme.text_width(content.title, Font::Title).ceil().min(title_room), BUTTON);
        let state = Rect::new(LEFT, title.bottom(), title_room, 20.0);
        let remove = Rect::new(title.right() + GAP, title.y + 1.0, BUTTON, BUTTON);

        let dial = Rect::new(LEFT + (RIGHT - LEFT - DIAL) / 2.0, DIAL_TOP, DIAL, DIAL);
        let mode_group = Rect::new(LEFT, BOTTOM - BIG_BUTTON, RIGHT - LEFT, BIG_BUTTON);
        let inside = mode_group.inset(GROUP_INSET, GROUP_INSET);
        let mode_width = (inside.w + GROUP_INSET) / content.mode_count as f32 - GROUP_INSET;
        let modes = (0..content.mode_count).map(|i| Rect { x: inside.x + (mode_width + GROUP_INSET) * i as f32, w: mode_width, ..inside }).collect();
        let live = Rect::new(LEFT, mode_group.y - 20.0 - LIVE_HEIGHT, RIGHT - LEFT, LIVE_HEIGHT);
        let frames_left = live.x + 3.0 * READOUT_WIDTH;
        let frames = Rect::new(frames_left, live.y, live.right() - frames_left, live.h);

        Self { sidebar, logo, games, add, title, state, remove, toggle, dial, live, frames, mode_group, modes, notice, notice_text, notice_action }
    }

    /// O campo do número, no centro do mostrador, sem o vazio que a linha tem embaixo e que cobriria a legenda.
    pub fn fps(&self, line_height: f32) -> Rect {
        let (width, center) = (176.0, self.dial.y + DIAL / 2.0 - 10.0);
        Rect::new(self.dial.x + (DIAL - width) / 2.0, center - line_height / 2.0, width, line_height * 0.9)
    }

    pub fn readout(&self, index: usize) -> Rect {
        Rect { x: self.live.x + READOUT_WIDTH * index as f32, w: READOUT_WIDTH - GAP, ..self.live }
    }
}
