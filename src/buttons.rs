//! A pintura dos botões, chaves e opções: a aparência de cada um em cada estado.

use crate::layout::{SWITCH_MARGIN, SWITCH_WIDTH};
use crate::paint::*;

const PLUS: &str = "\u{E710}";

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonLook {
    /// Uma entre várias, sobre o fundo do grupo.
    Option,
    Remove,
    Add,
    OnNotice,
    Switch,
}

#[derive(Clone, Copy)]
pub struct ButtonState {
    pub is_hot: bool,
    pub is_pressed: bool,
    pub is_enabled: bool,
    /// Chave ligada, opção escolhida ou botão em destaque.
    pub is_marked: bool,
    pub shows_focus: bool,
}

pub fn draw_button(p: &Painter, area: Rect, label: &str, look: ButtonLook, state: ButtonState) {
    p.fill(area, match look {
        ButtonLook::Add | ButtonLook::Switch => PANEL,
        ButtonLook::Remove | ButtonLook::Option => CANVAS,
        ButtonLook::OnNotice => CONTROL,
    });
    let is_lit = state.is_enabled && (state.is_marked || state.is_hot);
    let ink = if !state.is_enabled {
        DISABLED
    } else if is_lit || look != ButtonLook::Option {
        FOREGROUND
    } else {
        MUTED
    };
    match look {
        ButtonLook::Switch => draw_switch(p, area, label, state.is_marked),
        ButtonLook::Add => draw_add(p, area, label, state),
        ButtonLook::Option => {
            if is_lit {
                p.round(area, 5.0, if state.is_marked { BORDER } else { face(state, CONTROL) });
            }
            p.text(label, area, Font::Body, ink, Align::Center);
        }
        ButtonLook::Remove | ButtonLook::OnNotice => {
            p.round(area, 6.0, face(state, if look == ButtonLook::Remove { CONTROL } else { BORDER }));
            p.text(label, area, Font::Body, ink, Align::Center);
        }
    }
    if state.shows_focus {
        p.ring(area, 6.0, 2.0, if look == ButtonLook::Add && state.is_marked { FOREGROUND } else { ACCENT });
    }
}

/// O fundo de um botão neutro: clareia sob o mouse e escurece ao ser apertado.
fn face(state: ButtonState, at_rest: Color) -> Color {
    if !state.is_enabled || !state.is_hot {
        at_rest
    } else if state.is_pressed {
        CANVAS
    } else {
        HOVER
    }
}

/// Em destaque só quando não há jogo nenhum, e adicionar é o que falta fazer.
fn draw_add(p: &Painter, area: Rect, label: &str, state: ButtonState) {
    const ICON: f32 = 14.0;
    const GAP: f32 = 8.0;
    let is_primary = state.is_marked && state.is_enabled;
    let (fill, ink) = match (is_primary, state.is_hot && !state.is_pressed) {
        (true, true) => (ACCENT_HOVER, CANVAS),
        (true, false) => (ACCENT, CANVAS),
        (false, _) => (face(state, CONTROL), if state.is_enabled { FOREGROUND } else { DISABLED }),
    };
    p.round(area, 6.0, fill);
    // O ícone e o texto se centram juntos.
    let left = area.x + (area.w - ICON - GAP - p.theme.text_width(label, Font::Body)) / 2.0;
    p.text(PLUS, Rect { x: left, w: ICON + 2.0, ..area }, Font::Icon, ink, Align::Left);
    p.text(label, Rect { x: left + ICON + GAP, ..area }, Font::Body, ink, Align::Left);
}

fn draw_switch(p: &Painter, area: Rect, label: &str, is_on: bool) {
    let area = area.inset(SWITCH_MARGIN, 0.0);
    let track = Rect::new(area.right() - SWITCH_WIDTH, area.y + (area.h - 20.0) / 2.0, SWITCH_WIDTH, 20.0);
    p.round(track, 10.0, if is_on { ACCENT } else { TRACK });
    let knob = if is_on { track.right() - 17.0 } else { track.x + 3.0 };
    p.dot(knob, track.y + 3.0, 14.0, if is_on { CANVAS } else { FOREGROUND });
    p.text(label, area, Font::Body, FOREGROUND, Align::Left);
}
