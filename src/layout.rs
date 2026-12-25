//! Where each part of the window goes, in DIPs: one row per game, the notice when there is one, and the footer. The height follows the content.

use crate::frame::{CAPTION_HEIGHT, WIDTH};
use crate::paint::{Font, Rect, Theme};

const EDGE: f32 = 10.0;
const GAP: f32 = 8.0;
pub const PILL: (f32, f32) = (292.0, 44.0);
const ROW_PITCH: f32 = PILL.1 + 6.0;
/// With more games than this, the list scrolls.
pub const VISIBLE_ROWS: usize = 9;
const FOOTER: f32 = 40.0;
const FOOTER_BUTTON: f32 = 28.0;
const BUTTON: f32 = 30.0;
pub const ICON: f32 = 28.0;
pub const LOGO: f32 = 18.0;

pub struct Notice<'a> {
    pub text: &'a str,
    /// Empty when the notice has no button.
    pub action: &'a str,
}

/// What changes the layout.
pub struct Content<'a> {
    pub row_count: usize,
    /// The first visible row.
    pub first_row: usize,
    pub mode: &'a str,
    pub notice: Option<Notice<'a>>,
}

#[derive(Default)]
pub struct Row {
    pub pill: Rect,
    pub number: Rect,
}

#[derive(Default)]
pub struct Layout {
    pub height: f32,
    pub logo: Rect,
    /// The title bar text.
    pub caption: Rect,
    /// One per game; `None` for those scrolled out of view.
    pub rows: Vec<Option<Row>>,
    pub add: Rect,
    pub mode: Rect,
    pub notice: Rect,
    pub notice_text: Rect,
    pub notice_action: Rect,
}

impl Layout {
    pub fn new(theme: &Theme, content: &Content) -> Self {
        let logo = Rect::new(EDGE + 2.0, (CAPTION_HEIGHT - LOGO) / 2.0, LOGO, LOGO);
        let caption = Rect::new(logo.right() + GAP, 0.0, 240.0, CAPTION_HEIGHT);

        let top = CAPTION_HEIGHT + 2.0;
        let rows = (0..content.row_count)
            .map(|index| {
                let place = index.checked_sub(content.first_row).filter(|&place| place < VISIBLE_ROWS)?;
                let pill = Rect::new(EDGE, top + ROW_PITCH * place as f32, PILL.0, PILL.1);
                let number = Rect { x: pill.right() + GAP, w: WIDTH - EDGE - pill.right() - GAP, ..pill };
                Some(Row { pill, number })
            })
            .collect();
        let mut bottom = top + ROW_PITCH * content.row_count.min(VISIBLE_ROWS) as f32;

        let (mut notice, mut notice_text, mut notice_action) = Default::default();
        if let Some(Notice { text, action }) = &content.notice {
            let width = WIDTH - 2.0 * EDGE;
            let inner_width = width - 24.0;
            let text_height = theme.paragraph_height(text, inner_width, Font::Body);
            let button_height = if action.is_empty() { 0.0 } else { BUTTON + GAP };
            notice = Rect::new(EDGE, bottom + 2.0, width, text_height + button_height + 22.0);
            notice_text = Rect::new(notice.x + 12.0, notice.y + 10.0, inner_width, text_height);
            if !action.is_empty() {
                notice_action = Rect::new(notice_text.x, notice_text.bottom() + GAP, theme.text_width(action, Font::Body).ceil() + 24.0, BUTTON);
            }
            bottom = notice.bottom() + EDGE - 4.0;
        }

        // Without RTSS there are no games, and the footer would have nothing to do.
        let footer = if content.row_count > 0 { FOOTER } else { 4.0 };
        let button = |text: &str| Rect::new(EDGE - 4.0, bottom + (FOOTER - FOOTER_BUTTON) / 2.0 - 1.0, theme.text_width(text, Font::Small).ceil() + 34.0, FOOTER_BUTTON);
        let add = button(crate::controls::ADD_LABEL);
        let mode = button(content.mode);
        let mode = Rect { x: WIDTH - EDGE + 4.0 - mode.w, ..mode };
        Self { height: bottom + footer, logo, caption, rows, add, mode, notice, notice_text, notice_action }
    }
}
