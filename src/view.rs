//! Desenha a janela: textos, números, a linha do tempo do quadro e o gráfico. Os botões estão em `buttons`.

use crate::app::App;
use crate::paint::*;
use crate::readings::Readings;
use crate::settings::LimitSettings;

const VISIBLE_FRAMES: usize = 300;
const GRAPH_LABEL_WIDTH: f32 = 62.0;
const PANEL_RADIUS: f32 = 10.0;
/// O começo do texto na barra lateral, depois da coluna dos ícones.
pub const SIDEBAR_TEXT: f32 = 32.0;
const SEARCH: &str = "\u{E721}";
const ALL_GAMES: &str = "\u{E71D}";
pub const MISSING: &str = "\u{2013}";

pub fn draw_window(p: &Painter, app: &App) {
    let l = &app.layout;
    p.fill(Rect::new(l.sidebar.right(), 0.0, 4000.0, 4000.0), CANVAS);
    p.fill(l.sidebar, PANEL);
    edit_frame(p, l.filter, if app.is_filter_focused() { ACCENT } else { BORDER });
    p.text(SEARCH, icon_lane(l.filter), Font::Icon, MUTED, Align::Center);
    if app.is_connected() {
        draw_settings(p, app);
        draw_live(p, app);
    }
    if let Some(notice) = &app.notice {
        p.round(l.notice, PANEL_RADIUS, CONTROL);
        let text = l.notice.inset(16.0, 4.0);
        p.paragraph(&notice.text, Rect { w: l.notice_action.x - 12.0 - text.x, ..text }, Font::Body, FOREGROUND);
    }
}

fn icon_lane(row: Rect) -> Rect {
    Rect { w: SIDEBAR_TEXT, ..row }
}

fn draw_settings(p: &Painter, app: &App) {
    let l = &app.layout;
    let game = app.selected_game();
    p.text(game.title(), l.title, Font::Title, FOREGROUND, Align::Left);
    p.text(&app.readings.state, l.state, Font::Small, MUTED, Align::Left);

    p.round(l.settings, PANEL_RADIUS, PANEL);
    let fps_border = if app.fps_error.is_some() { DANGER } else if app.is_fps_focused() { ACCENT } else { BORDER };
    edit_frame(p, l.fps, fps_border);
    p.round(l.preset_group, 8.0, CANVAS);
    let unit = if game.settings.fps > 0.0 { MUTED } else { DISABLED };
    p.text("FPS", Rect { w: l.fps.w - 12.0, ..l.fps }, Font::Small, unit, Align::Right);
    if let Some(error) = &app.fps_error {
        p.text(error, l.fps_error, Font::Small, DANGER, Align::Left);
    }
    p.text("Pacing", l.mode_label, Font::Body, FOREGROUND, Align::Left);
    p.round(l.mode_group, 8.0, CANVAS);
    p.text(app.mode_description(), l.mode_text, Font::Small, MUTED, Align::Left);
}

fn draw_live(p: &Painter, app: &App) {
    let l = &app.layout;
    let (r, game) = (&app.readings, app.selected_game());
    p.round(l.live, PANEL_RADIUS, PANEL);
    if !r.is_live {
        let title = if game.is_global() { "No other game running" } else { "Not running" };
        let top = l.live.y + (l.live.h - 44.0) / 2.0;
        p.text(title, Rect { y: top, h: 22.0, ..l.live }, Font::Body, FOREGROUND, Align::Center);
        let hint = "Start the game to see its FPS, latency and frame times.";
        p.text(hint, Rect { y: top + 24.0, h: 20.0, ..l.live }, Font::Small, MUTED, Align::Center);
        return;
    }
    for (i, (label, value)) in [("FPS", &r.fps), ("1% low", &r.low), ("Input latency", &r.latency), ("Late frames", &r.late)].into_iter().enumerate() {
        let cell = l.readout(i);
        if i > 0 {
            p.fill(Rect::new(cell.x - 16.0, cell.y + 2.0, 1.0, cell.h - 4.0), BORDER);
        }
        p.text(label, Rect { h: 18.0, ..cell }, Font::Small, MUTED, Align::Left);
        p.text(value, Rect { y: cell.y + 18.0, h: 32.0, ..cell }, Font::Readout, FOREGROUND, Align::Left);
    }
    if game.settings.can_cut_latency() {
        draw_timeline(p, l.timeline, &game.settings, r.work_ms);
    }
    p.text("Time per frame, last 300 frames", l.graph_label, Font::Small, MUTED, Align::Left);
    draw_graph(p, l.graph, r, game.settings.target_ms());
}

fn edit_frame(p: &Painter, area: Rect, border: Color) {
    p.round(area, 6.0, CONTROL);
    p.ring(area, 6.0, 1.0, border);
}

/// Um quadro do começo ao fim: a espera, a leitura do input, o trabalho do jogo e a folga até a entrega.
fn draw_timeline(p: &Painter, area: Rect, settings: &LimitSettings, work_ms: Option<f64>) {
    const BAR_TOP: f32 = 25.0;
    const BAR_HEIGHT: f32 = 12.0;
    let frame_ms = settings.target_ms();
    let wait_ms = frame_ms * f64::from(settings.latency_cut) / 100.0;
    let busy_ms = work_ms.unwrap_or(0.0).min(frame_ms - wait_ms);
    let x = |ms: f64| area.x + (ms / frame_ms) as f32 * area.w;

    let segment = |name: &str, from: f64, to: f64, fill: Color, ink: Color| {
        let gap = if to < frame_ms { 2.0 } else { 0.0 };
        let bar = Rect::new(x(from), area.y + BAR_TOP, x(to) - x(from) - gap, BAR_HEIGHT);
        if bar.w <= 0.0 {
            return;
        }
        p.round(bar, 3.0, fill);
        let time = format!("{:.1} ms", to - from);
        let full = format!("{name} {time}");
        let label = if p.theme.text_width(&full, Font::Small) <= bar.w { full } else { time };
        if p.theme.text_width(&label, Font::Small) <= bar.w {
            p.text(&label, Rect::new(bar.x, bar.bottom() + 7.0, bar.w + 2.0, 18.0), Font::Small, ink, Align::Left);
        }
    };
    segment("Waits", 0.0, wait_ms, BORDER, MUTED);
    segment("Game works", wait_ms, wait_ms + busy_ms, ACCENT, FOREGROUND);
    let rest = if work_ms.is_some() { "Holds" } else { "Game works, then holds the frame" };
    segment(rest, wait_ms + busy_ms, frame_ms, BORDER, MUTED);

    // O input é lido onde a espera termina: é dali que a latência conta.
    let input = x(wait_ms).max(area.x + 1.0);
    p.fill(Rect::new(input - 1.0, area.y + BAR_TOP - 4.0, 2.0, BAR_HEIGHT + 8.0), FOREGROUND);
    let labels = Rect { h: 18.0, ..area };
    let reads = "Reads your input";
    let reads_x = x(wait_ms).min(area.right() - p.theme.text_width(reads, Font::Small) - 110.0);
    p.text(reads, Rect { x: reads_x, w: area.right() - reads_x, ..labels }, Font::Small, FOREGROUND, Align::Left);
    p.text("Frame out", labels, Font::Small, FOREGROUND, Align::Right);
}

/// Linha de tempo por quadro, com a escala partindo de zero e uma guia no alvo do limite.
fn draw_graph(p: &Painter, area: Rect, readings: &Readings, target_ms: f64) {
    let plot = Rect { w: area.w - GRAPH_LABEL_WIDTH, h: area.h - 1.0, ..area };
    let frames = &readings.frametimes_ms[readings.frametimes_ms.len().saturating_sub(VISIBLE_FRAMES)..];
    if plot.w <= 0.0 || plot.h <= 20.0 || frames.len() < 2 {
        return;
    }
    p.fill(Rect::new(plot.x, plot.bottom(), plot.w, 1.0), BORDER);

    // Um engasgo isolado sai pelo topo em vez de achatar o resto da linha.
    let mut sorted = frames.to_vec();
    sorted.sort_by(f64::total_cmp);
    let scale = sorted[sorted.len() * 98 / 100].max(target_ms) * 1.5;
    let y = |ms: f64| plot.bottom() - (ms / scale).min(1.0) as f32 * plot.h;
    let guide = if target_ms > 0.0 { target_ms } else { scale };
    if target_ms > 0.0 {
        p.dashed_line((plot.x, y(guide)), (plot.right(), y(guide)), DISABLED);
    }
    let label = Rect::new(plot.right() + 8.0, (y(guide) - 9.0).max(plot.y), GRAPH_LABEL_WIDTH - 8.0, 18.0);
    p.text(&format!("{guide:.1} ms"), label, Font::Small, MUTED, Align::Right);

    let step = plot.w / (VISIBLE_FRAMES - 1) as f32;
    let left = plot.right() - step * (frames.len() - 1) as f32;
    p.polyline(frames.iter().enumerate().map(|(i, &ms)| (left + step * i as f32, y(ms))), 1.5, ACCENT);
}

pub fn draw_game_row(p: &Painter, area: Rect, app: &App, row: usize, is_selected: bool, has_focus: bool) {
    p.fill(area, PANEL);
    let Some(game) = app.game_in_row(row) else { return };
    if is_selected || app.hovered_row == Some(row) {
        p.round(area, 6.0, if is_selected { HOVER } else { CONTROL });
    }
    if has_focus {
        p.ring(area, 6.0, 2.0, ACCENT);
    }
    let lane = icon_lane(area);
    if game.is_global() {
        p.text(ALL_GAMES, lane, Font::Icon, MUTED, Align::Center);
    } else if game.is_running {
        p.dot(lane.x + (lane.w - 8.0) / 2.0, lane.y + (lane.h - 8.0) / 2.0, 8.0, ACCENT);
    }
    let summary = game.summary();
    let summary_width = p.theme.text_width(&summary, Font::Small);
    let text = Rect::new(area.x + SIDEBAR_TEXT, area.y, area.w - SIDEBAR_TEXT - 10.0, area.h);
    p.text(game.title(), Rect { w: text.w - summary_width - 8.0, ..text }, Font::Body, FOREGROUND, Align::Left);
    p.text(&summary, text, Font::Small, MUTED, Align::Right);
}
