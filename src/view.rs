//! Desenha o que não é controle: a barra de título, com os números do jogo aberto, e os avisos.

use crate::app::App;
use crate::frame::{WIDTH, draw_frame_buttons};
use crate::paint::*;

pub fn draw_window(p: &Painter, app: &App) {
    let l = &app.layout;
    p.fill(Rect::new(0.0, 0.0, WIDTH, l.height), CANVAS);
    p.icon(app.logo(), l.logo);
    p.text("FrameTempo", l.caption, Font::Small, FOREGROUND, Align::Left);
    if let Some(numbers) = app.live_numbers() {
        let name_width = p.theme.text_width("FrameTempo", Font::Small);
        p.text(numbers, Rect { x: l.caption.x + name_width + 12.0, w: l.caption.w - name_width - 12.0, ..l.caption }, Font::Small, MUTED, Align::Left);
    }
    draw_frame_buttons(p);
    if let Some(notice) = &app.notice {
        p.round(l.notice, 10.0, CONTROL);
        p.paragraph(&notice.text, l.notice_text, Font::Body, FOREGROUND);
    }
}
