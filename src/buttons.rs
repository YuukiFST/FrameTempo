//! A pintura dos botões, em cada estado.

use crate::paint::*;

const PLUS: &str = "\u{E710}";
const CHEVRON: &str = "\u{E70D}";
const RADIUS: f32 = 8.0;
const GLYPH: f32 = 14.0;
const INSET: f32 = 8.0;

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonLook {
    Add,
    /// Abre um menu.
    Mode,
    OnNotice,
}

#[derive(Clone, Copy)]
pub struct ButtonState {
    pub is_hot: bool,
    pub is_pressed: bool,
    pub shows_focus: bool,
}

pub fn draw_button(p: &Painter, area: Rect, label: &str, look: ButtonLook, state: ButtonState) {
    let is_raised = state.is_hot && !state.is_pressed;
    if look == ButtonLook::OnNotice {
        p.fill(area, CONTROL);
        p.round(area, RADIUS, if is_raised { EDGE_SELECTED } else { TILE });
        p.text(label, area, Font::Body, FOREGROUND, Align::Center);
    } else {
        p.fill(area, CANVAS);
        if is_raised {
            p.round(area, RADIUS, CONTROL);
        }
        let ink = if state.is_hot { FOREGROUND } else { MUTED };
        let (glyph, glyph_x, text_x) = match look {
            ButtonLook::Add => (PLUS, area.x + INSET, area.x + INSET + GLYPH + 4.0),
            _ => (CHEVRON, area.right() - INSET - GLYPH, area.x + INSET),
        };
        p.text(glyph, Rect { x: glyph_x, w: GLYPH, ..area }, Font::FrameIcon, ink, Align::Center);
        p.text(label, Rect { x: text_x, w: area.w - GLYPH - INSET - 4.0, ..area }, Font::Small, ink, Align::Left);
    }
    if state.shows_focus {
        p.ring(area, RADIUS, 2.0, LIGHT);
    }
}
