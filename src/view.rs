//! Desenha a janela: o nome do jogo, os números ao vivo, o aviso e os ícones da faixa. O mostrador está em `dial`.

use crate::app::App;
use crate::frame::{HEIGHT, WIDTH, draw_frame_buttons};
use crate::layout::{ICON, TILE, TILE_INSET};
use crate::paint::*;

const ALL_GAMES: &str = "\u{E71D}";
pub const MISSING: &str = "\u{2013}";
const TILE_RADIUS: f32 = 12.0;

pub fn draw_window(p: &Painter, app: &App) {
    let l = &app.layout;
    p.fill(Rect::new(0.0, 0.0, WIDTH, HEIGHT), CANVAS);
    draw_frame_buttons(p);
    if app.is_connected() {
        p.text(app.selected_game().title(), l.title, Font::Title, FOREGROUND, Align::Left);
        draw_side(p, app);
    }
    if let Some(notice) = &app.notice {
        p.round(l.notice, 14.0, CONTROL);
        p.paragraph(&notice.text, l.notice_text, Font::Small, FOREGROUND);
    }
}

fn draw_side(p: &Painter, app: &App) {
    let (l, r) = (&app.layout, &app.readings);
    if !r.is_live {
        let (title, hint) = if app.selected_game().is_global() {
            ("No other game running", "This limit applies to every game that is not on the left.")
        } else {
            ("Not running", "Start the game to see its FPS, frame time and latency.")
        };
        p.text(title, Rect { h: 22.0, ..l.side }, Font::Body, FOREGROUND, Align::Left);
        p.paragraph(hint, Rect { y: l.side.y + 26.0, h: 36.0, ..l.side }, Font::Small, MUTED);
        return;
    }
    for (i, (label, value, unit)) in [(r.source.as_str(), &r.fps, "FPS"), ("Frame time", &r.frame_time, "ms"), ("Input latency", &r.latency, "ms")].into_iter().enumerate() {
        let cell = l.readout(i);
        p.text(label, Rect { h: 18.0, ..cell }, Font::Small, MUTED, Align::Left);
        let line = Rect { y: cell.y + 17.0, h: 42.0, ..cell };
        p.text(value, line, Font::Readout, FOREGROUND, Align::Left);
        if value != MISSING {
            let x = line.x + p.theme.text_width(value, Font::Readout) + 6.0;
            // Na mesma linha de base do número.
            p.text(unit, Rect { x, y: line.y + 7.0, w: 40.0, ..line }, Font::Body, MUTED, Align::Left);
        }
    }
}

pub fn draw_game_tile(p: &Painter, row: Rect, app: &App, index: usize, is_selected: bool, has_focus: bool) {
    p.fill(row, CANVAS);
    let Some(game) = app.games().get(index) else { return };
    let tile = Rect::new(row.x + TILE_INSET, row.y + (row.h - TILE) / 2.0, TILE, TILE);
    p.round(tile, TILE_RADIUS, HOVER);
    if let Some(icon) = app.icon_of(game) {
        p.icon(icon, tile.inset((TILE - ICON) / 2.0, (TILE - ICON) / 2.0));
    } else if game.is_global() {
        p.text(ALL_GAMES, tile, Font::Icon, FOREGROUND, Align::Center);
    } else {
        p.text(&initials(game.title()), tile, Font::BodyStrong, FOREGROUND, Align::Center);
    }
    if is_selected {
        // A ponta esquerda fica fora da faixa, e só o lado de dentro aparece arredondado.
        p.round(Rect::new(row.x - 4.0, tile.y + 10.0, 8.0, TILE - 20.0), 4.0, ACCENT);
    } else {
        p.veil(tile, CANVAS, if app.hovered_row == Some(index) { 0x20 } else { 0x68 });
    }
    if game.is_running {
        p.dot(tile.right() - 9.0, tile.bottom() - 9.0, 14.0, CANVAS);
        p.dot(tile.right() - 7.0, tile.bottom() - 7.0, 10.0, ACCENT);
    }
    if has_focus {
        p.ring(tile.inset(-4.0, -4.0), TILE_RADIUS + 4.0, 2.0, FOREGROUND);
    }
}

/// As duas primeiras maiúsculas do nome, ou as duas primeiras letras quando não há.
fn initials(title: &str) -> String {
    let capitals: String = title.chars().filter(|c| c.is_uppercase()).take(2).collect();
    if capitals.chars().count() == 2 { capitals } else { title.chars().take(2).collect::<String>().to_uppercase() }
}
