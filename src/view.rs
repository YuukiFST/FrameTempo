//! Desenha a janela: a barra lateral, o nome do jogo, os números ao vivo e os avisos. O mostrador está em `dial`.

use crate::app::App;
use crate::frame::{HEIGHT, WIDTH, draw_frame_buttons};
use crate::layout::{ICON, ROW_GAP, TILE};
use crate::paint::*;

const ALL_GAMES: &str = "\u{E71D}";
pub const MISSING: &str = "\u{2013}";
const ROW_RADIUS: f32 = 12.0;
const TILE_RADIUS: f32 = 9.0;
const VISIBLE_BLOCKS: usize = 48;
/// Quanto um quadro pode passar do esperado antes de a barra dele chamar atenção.
const LATE_RATIO: f64 = 1.25;

pub fn draw_window(p: &Painter, app: &App) {
    let l = &app.layout;
    p.fill(Rect::new(0.0, 0.0, WIDTH, HEIGHT), CANVAS);
    p.fill(l.sidebar, PANEL);
    p.icon(app.logo(), l.logo);
    p.text("FrameTempo", Rect { x: l.logo.right() + 10.0, w: 160.0, ..l.logo }, Font::BodyStrong, FOREGROUND, Align::Left);
    draw_frame_buttons(p);
    if app.is_connected() {
        p.text(app.selected_game().title(), l.title, Font::Title, FOREGROUND, Align::Left);
        p.text(&state_of(app), l.state, Font::Small, MUTED, Align::Left);
        draw_live(p, app);
        p.round(l.mode_group, ROW_RADIUS, CONTROL);
    }
    if let Some(notice) = &app.notice {
        p.round(l.notice, ROW_RADIUS, CONTROL);
        p.paragraph(&notice.text, l.notice_text, Font::Small, FOREGROUND);
    }
}

fn state_of(app: &App) -> String {
    let r = &app.readings;
    match (app.selected_game().is_global(), r.is_live) {
        (true, true) => format!("For every game not on the list. Now: {}", r.executable),
        (true, false) => "For every game not on the list".to_owned(),
        (false, true) => "Running now".to_owned(),
        (false, false) => "Not running".to_owned(),
    }
}

fn draw_live(p: &Painter, app: &App) {
    let (l, r) = (&app.layout, &app.readings);
    if !r.is_live {
        p.text("Start the game to see its frames here", l.live, Font::Small, MUTED, Align::Center);
        return;
    }
    for (i, (label, value)) in [("FPS now", &r.fps), ("Frame time", &r.frame_time), ("Input latency", &r.latency)].into_iter().enumerate() {
        let cell = l.readout(i);
        p.text(value, Rect { h: 26.0, ..cell }, Font::Readout, FOREGROUND, Align::Left);
        p.text(label, Rect { y: cell.y + 26.0, h: 18.0, ..cell }, Font::Small, MUTED, Align::Left);
    }
    draw_frames(p, l.frames, &r.slowest_ms, app.selected_game().settings.target_ms());
}

/// Uma barra por grupo de quadros, da altura do mais demorado: barras iguais são movimento liso, e um pico salta aos olhos.
fn draw_frames(p: &Painter, area: Rect, slowest_ms: &[f64], target_ms: f64) {
    let blocks = &slowest_ms[slowest_ms.len().saturating_sub(VISIBLE_BLOCKS)..];
    if blocks.is_empty() {
        return;
    }
    let mut sorted = blocks.to_vec();
    sorted.sort_by(f64::total_cmp);
    // Sem limite, ou com o jogo abaixo dele, o normal é o que o jogo vem fazendo.
    let usual_ms = sorted[sorted.len() / 2].max(target_ms);
    let pitch = area.w / VISIBLE_BLOCKS as f32;
    let left = area.right() - pitch * blocks.len() as f32;
    for (i, &ms) in blocks.iter().enumerate() {
        let height = (area.h * 0.5 * (ms / usual_ms) as f32).clamp(4.0, area.h);
        let bar = Rect::new(left + pitch * i as f32, area.bottom() - height, pitch - 2.0, height);
        p.round(bar, bar.w / 2.0, if ms > usual_ms * LATE_RATIO { FOREGROUND } else { ACCENT });
    }
}

pub fn draw_game_row(p: &Painter, row: Rect, app: &App, index: usize, is_selected: bool, has_focus: bool) {
    p.fill(row, PANEL);
    let Some(game) = app.games().get(index) else { return };
    let card = Rect { h: row.h - ROW_GAP, ..row };
    let is_hovered = app.hovered_row == Some(index);
    let background = if is_selected { SELECTED } else if is_hovered { HOVER } else { PANEL };
    p.round(card, ROW_RADIUS, background);

    let tile = Rect::new(card.x + 10.0, card.y + (card.h - TILE) / 2.0, TILE, TILE);
    if let Some(icon) = app.icon_of(game) {
        p.icon(icon, tile.inset((TILE - ICON) / 2.0, (TILE - ICON) / 2.0));
    } else {
        p.round(tile, TILE_RADIUS, if is_selected { TRACK } else { SELECTED });
        let (text, font) = if game.is_global() { (ALL_GAMES.to_owned(), Font::Icon) } else { (initials(game.title()), Font::BodyStrong) };
        p.text(&text, tile, font, FOREGROUND, Align::Center);
    }
    if game.is_running {
        p.dot(tile.right() - 9.0, tile.bottom() - 9.0, 14.0, background);
        p.dot(tile.right() - 7.0, tile.bottom() - 7.0, 10.0, ACCENT);
    }
    let text = Rect::new(tile.right() + 12.0, card.y + 9.0, card.right() - tile.right() - 24.0, 20.0);
    p.text(game.title(), text, Font::BodyStrong, FOREGROUND, Align::Left);
    p.text(&game.summary(), Rect { y: text.bottom(), h: 18.0, ..text }, Font::Small, MUTED, Align::Left);
    if has_focus {
        p.ring(card, ROW_RADIUS, 2.0, FOREGROUND);
    }
}

/// As duas primeiras maiúsculas do nome, ou as duas primeiras letras quando não há.
fn initials(title: &str) -> String {
    let capitals: String = title.chars().filter(|c| c.is_uppercase()).take(2).collect();
    if capitals.chars().count() == 2 { capitals } else { title.chars().take(2).collect::<String>().to_uppercase() }
}
