//! A pintura dos botões, da chave e dos modos: a aparência de cada um em cada estado.

use crate::layout::{SWITCH, SWITCH_MARGIN};
use crate::paint::*;

const PLUS: &str = "\u{E710}";
const TRASH: &str = "\u{E74D}";
/// A largura do ícone mais o vão até o texto.
const ICON_ADVANCE: f32 = 24.0;
const TILE_RADIUS: f32 = 12.0;
const BUTTON_RADIUS: f32 = 8.0;

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonLook {
    Mode,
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
    /// Chave ligada, modo escolhido ou botão em destaque.
    pub is_marked: bool,
    pub shows_focus: bool,
}

pub fn draw_button(p: &Painter, area: Rect, label: &str, look: ButtonLook, state: ButtonState) {
    p.fill(area, match look {
        ButtonLook::OnNotice | ButtonLook::Mode => CONTROL,
        ButtonLook::Add => PANEL,
        ButtonLook::Remove | ButtonLook::Switch => CANVAS,
    });
    let radius = if look == ButtonLook::Add { TILE_RADIUS } else { BUTTON_RADIUS };
    match look {
        ButtonLook::Switch => draw_switch(p, area.inset(SWITCH_MARGIN, SWITCH_MARGIN), state),
        ButtonLook::Add => {
            // Em destaque só quando não há jogo nenhum, e adicionar é o que falta fazer.
            let is_primary = state.is_marked && state.is_enabled;
            p.round(area, radius, if is_primary { if state.is_hot { ACCENT_HOVER } else { ACCENT } } else { face(state, CONTROL) });
            let ink = if is_primary { CANVAS } else { ink(state, FOREGROUND) };
            // O ícone e o texto se centram juntos.
            let left = area.x + (area.w - ICON_ADVANCE - p.theme.text_width(label, Font::Body)) / 2.0;
            p.text(PLUS, Rect { x: left, ..area }, Font::Icon, ink, Align::Left);
            p.text(label, Rect { x: left + ICON_ADVANCE, ..area }, Font::Body, ink, Align::Left);
        }
        ButtonLook::Remove => {
            p.round(area, radius, face(state, CANVAS));
            p.text(TRASH, area, Font::Icon, ink(state, MUTED), Align::Center);
        }
        ButtonLook::Mode => {
            p.round(area, radius, if state.is_marked { SELECTED } else { face(state, CONTROL) });
            p.text(label, area, if state.is_marked { Font::BodyStrong } else { Font::Body }, ink(state, MUTED), Align::Center);
        }
        ButtonLook::OnNotice => {
            p.round(area, radius, if state.is_hot && !state.is_pressed { TRACK } else { SELECTED });
            p.text(label, area, Font::Body, FOREGROUND, Align::Center);
        }
    }
    if state.shows_focus {
        p.ring(area, radius, 2.0, FOREGROUND);
    }
}

fn ink(state: ButtonState, at_rest: Color) -> Color {
    if !state.is_enabled {
        DISABLED
    } else if state.is_hot || state.is_marked {
        FOREGROUND
    } else {
        at_rest
    }
}

/// O fundo de um botão neutro: clareia sob o mouse e volta ao ser apertado.
fn face(state: ButtonState, at_rest: Color) -> Color {
    if state.is_enabled && state.is_hot && !state.is_pressed { HOVER } else { at_rest }
}

fn draw_switch(p: &Painter, track: Rect, state: ButtonState) {
    let is_on = state.is_marked;
    p.round(track, SWITCH.1 / 2.0, if is_on { ACCENT } else { TRACK });
    let knob = if is_on { track.right() - 24.0 } else { track.x + 4.0 };
    p.dot(knob, track.y + 4.0, 20.0, if is_on { CANVAS } else { FOREGROUND });
}
