//! Desenha o que não é controle do Windows: textos, números, a linha do tempo do quadro e o gráfico.

use crate::app::App;
use crate::readings::Readings;
use crate::paint::*;
use crate::settings::LimitSettings;

const VISIBLE_FRAMES: usize = 300;
const GRAPH_LABEL_WIDTH: f32 = 62.0;
pub const MISSING: &str = "\u{2013}";

pub fn draw_window(p: &Painter, app: &App) {
    let l = &app.layout;
    p.fill(Rect::new(l.sidebar.right(), 0.0, 4000.0, 4000.0), CANVAS);
    p.fill(l.sidebar, SIDEBAR);
    edit_frame(p, l.filter, app.is_filter_focused());
    if app.is_connected() {
        draw_editor(p, app);
    }
    if let Some(notice) = &app.notice {
        p.round(l.notice, 6.0, CONTROL);
        let text = l.notice.inset(12.0, 4.0);
        p.paragraph(&notice.text, Rect { w: l.notice_action.x - 12.0 - text.x, ..text }, Font::Body, FOREGROUND);
    }
}

fn draw_editor(p: &Painter, app: &App) {
    let l = &app.layout;
    let game = app.selected_game();
    p.text(game.title(), l.title, Font::Title, FOREGROUND, Align::Left);
    p.text(&app.readings.state, l.state, Font::Small, MUTED, Align::Left);
    edit_frame(p, l.fps, app.is_fps_focused());
    if let Some(error) = &app.fps_error {
        p.text(error, l.fps_error, Font::Small, DANGER, Align::Left);
    }
    p.round(l.mode_group, 6.0, CONTROL);
    p.text(app.mode_description(), l.mode_text, Font::Small, MUTED, Align::Left);

    p.round(l.readouts, 8.0, SIDEBAR);
    let r = &app.readings;
    for (i, (label, value)) in [("FPS", &r.fps), ("1% low", &r.low), ("Input latency", &r.latency), ("Late frames", &r.late)].into_iter().enumerate() {
        let cell = l.readout(i);
        p.text(label, Rect { h: 18.0, ..cell }, Font::Small, MUTED, Align::Left);
        p.text(value, Rect { y: cell.y + 18.0, h: 36.0, ..cell }, Font::Readout, FOREGROUND, Align::Left);
    }
    if game.settings.can_cut_latency() {
        draw_timeline(p, l.timeline, &game.settings, r.work_ms);
    }
    p.text("Time per frame, last 300 frames", l.graph_label, Font::Small, MUTED, Align::Left);
    draw_graph(p, l.graph, r, game.settings.target_ms());
}

fn edit_frame(p: &Painter, area: Rect, is_focused: bool) {
    p.round(area, 6.0, CONTROL);
    p.ring(area, 6.0, 1.0, if is_focused { ACCENT } else { BORDER });
}

/// Um quadro do começo ao fim: a espera, a leitura do input, o trabalho do jogo e a folga até a entrega.
fn draw_timeline(p: &Painter, area: Rect, settings: &LimitSettings, work_ms: Option<f64>) {
    const BAR_TOP: f32 = 24.0;
    const BAR_HEIGHT: f32 = 20.0;
    let frame_ms = settings.target_ms();
    let wait_ms = frame_ms * f64::from(settings.latency_cut) / 100.0;
    let busy_ms = work_ms.unwrap_or(0.0).min(frame_ms - wait_ms);
    let x = |ms: f64| area.x + (ms / frame_ms) as f32 * area.w;

    let segment = |name: &str, from: f64, to: f64, fill: Color, ink: Color| {
        let bar = Rect::new(x(from), area.y + BAR_TOP, x(to) - x(from) - 2.0, BAR_HEIGHT);
        if bar.w <= 0.0 {
            return;
        }
        p.round(bar, 3.0, fill);
        let time = format!("{:.1} ms", to - from);
        let full = format!("{name} {time}");
        let label = if p.theme.text_width(&full, Font::Small) <= bar.w { full } else { time };
        if p.theme.text_width(&label, Font::Small) <= bar.w {
            p.text(&label, Rect::new(bar.x, bar.bottom() + 6.0, bar.w + 2.0, 18.0), Font::Small, ink, Align::Left);
        }
    };
    segment("Waits", 0.0, wait_ms, BORDER, MUTED);
    segment("Game works", wait_ms, wait_ms + busy_ms, ACCENT, FOREGROUND);
    let rest = if work_ms.is_some() { "Holds" } else { "Game works, then holds the frame" };
    segment(rest, wait_ms + busy_ms, frame_ms, BORDER, MUTED);

    // O input é lido onde a espera termina: é dali que a latência conta.
    let input = x(wait_ms).max(area.x + 1.0);
    p.fill(Rect::new(input - 1.0, area.y + BAR_TOP - 6.0, 2.0, BAR_HEIGHT + 12.0), FOREGROUND);
    let labels = Rect { h: 18.0, ..area };
    let reads = "Reads your input";
    let reads_x = (input - 1.0).min(area.right() - p.theme.text_width(reads, Font::Small) - 110.0);
    p.text(reads, Rect { x: reads_x, w: area.right() - reads_x, ..labels }, Font::Small, FOREGROUND, Align::Left);
    p.text("Frame out", labels, Font::Small, FOREGROUND, Align::Right);
}

/// Linha de tempo por quadro, com a escala partindo de zero e uma guia no alvo do limite.
fn draw_graph(p: &Painter, area: Rect, readings: &Readings, target_ms: f64) {
    let plot = Rect { w: area.w - GRAPH_LABEL_WIDTH, h: area.h - 1.0, ..area };
    if plot.w <= 0.0 || plot.h <= 20.0 {
        return;
    }
    p.fill(Rect::new(plot.x, plot.bottom(), plot.w, 1.0), BORDER);
    let frames = &readings.frametimes_ms[readings.frametimes_ms.len().saturating_sub(VISIBLE_FRAMES)..];
    if frames.len() < 2 {
        p.text("Start the game to see its frames here.", plot, Font::Small, MUTED, Align::Left);
        return;
    }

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
    p.text(&format!("{guide:.1} ms"), label, Font::Small, MUTED, Align::Left);

    let step = plot.w / (VISIBLE_FRAMES - 1) as f32;
    let left = plot.right() - step * (frames.len() - 1) as f32;
    p.polyline(frames.iter().enumerate().map(|(i, &ms)| (left + step * i as f32, y(ms))), 1.5, ACCENT);
}

pub fn draw_game_row(p: &Painter, area: Rect, app: &App, row: usize, is_selected: bool, has_focus: bool) {
    p.fill(area, SIDEBAR);
    let Some(game) = app.game_in_row(row) else { return };
    if is_selected || app.hovered_row == Some(row) {
        p.round(area, 6.0, if is_selected { HOVER } else { CONTROL });
    }
    if has_focus {
        p.ring(area, 6.0, 2.0, ACCENT);
    }
    if game.is_running {
        p.dot(area.x + 10.0, area.y + area.h / 2.0 - 3.0, 6.0, ACCENT);
    }
    let summary = game.summary();
    let summary_width = p.theme.text_width(&summary, Font::Body);
    let text = Rect::new(area.x + 24.0, area.y, area.w - 34.0, area.h);
    p.text(game.title(), Rect { w: text.w - summary_width - 8.0, ..text }, Font::Body, FOREGROUND, Align::Left);
    p.text(&summary, text, Font::Body, MUTED, Align::Right);
}

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonLook {
    Plain,
    OnSidebar,
    Primary,
    OnNotice,
    Switch,
    Mode,
}

#[derive(Clone, Copy)]
pub struct ButtonState {
    pub is_hot: bool,
    pub is_pressed: bool,
    pub is_enabled: bool,
    pub is_checked: bool,
    pub shows_focus: bool,
}

pub fn draw_button(p: &Painter, area: Rect, label: &str, look: ButtonLook, state: ButtonState) {
    let behind = match look {
        ButtonLook::Plain | ButtonLook::Switch => CANVAS,
        ButtonLook::OnSidebar | ButtonLook::Primary => SIDEBAR,
        ButtonLook::OnNotice | ButtonLook::Mode => CONTROL,
    };
    p.fill(area, behind);
    let ink = if state.is_enabled { FOREGROUND } else { DISABLED };
    match look {
        ButtonLook::Switch => {
            let track = Rect::new(area.x, area.y + 6.0, 36.0, 20.0);
            p.round(track, 10.0, if state.is_checked { ACCENT } else { BORDER });
            let knob = if state.is_checked { track.right() - 17.0 } else { track.x + 3.0 };
            p.dot(knob, track.y + 3.0, 14.0, if state.is_checked { CANVAS } else { FOREGROUND });
            p.text(label, Rect::new(track.right() + 8.0, area.y, area.w, area.h), Font::Body, ink, Align::Left);
        }
        ButtonLook::Mode => {
            if state.is_checked || state.is_hot {
                p.round(area, 4.0, if state.is_checked { BORDER } else { HOVER });
            }
            p.text(label, area, Font::Body, ink, Align::Center);
        }
        ButtonLook::Plain | ButtonLook::OnSidebar | ButtonLook::Primary | ButtonLook::OnNotice => {
            let is_lit = state.is_enabled && state.is_hot && !state.is_pressed;
            let face = match look {
                ButtonLook::Primary if state.is_enabled => if is_lit { ACCENT_HOVER } else { ACCENT },
                ButtonLook::OnNotice => if is_lit { HOVER } else { BORDER },
                _ => if is_lit { HOVER } else { CONTROL },
            };
            p.round(area, 6.0, face);
            let ink = if look == ButtonLook::Primary && state.is_enabled { CANVAS } else { ink };
            p.text(label, area, Font::Body, ink, Align::Center);
        }
    }
    if state.shows_focus {
        p.ring(area, 6.0, 2.0, if look == ButtonLook::Primary { FOREGROUND } else { ACCENT });
    }
}
