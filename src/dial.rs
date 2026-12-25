//! O mostrador que escolhe o limite: um controle deslizante do Windows, com teclado e leitor de tela, pintado e
//! arrastado em círculo.

use crate::controls::send;
use crate::layout::DIAL;
use crate::paint::*;
use std::f32::consts::{PI, TAU};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_DOWN, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};
use windows_sys::Win32::UI::Shell::DefSubclassProc;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Mensagens que o mostrador manda à janela; o ponto vai em `lparam`, em pixels do mostrador.
pub const DIAL_PRESSED: u32 = WM_APP + 1;
pub const DIAL_DRAGGED: u32 = WM_APP + 2;
pub const DIAL_RELEASED: u32 = WM_APP + 3;

/// O anel começa embaixo à esquerda e deixa livre o quarto de baixo, onde fica a chave.
const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;
const TICKS: usize = 70;
const TICKS_PER_MAJOR: usize = 10;
const OUTER: f32 = 156.0;
const TICK: f32 = 17.0;
const MAJOR_TICK: f32 = 23.0;
const KNOB: f32 = 147.0;
/// Dentro deste raio fica o número, que se edita em vez de arrastar.
const INNER: f32 = 112.0;
const SLOWEST: f64 = 30.0;

#[derive(Clone, Copy)]
pub struct DialRange {
    pub maximum: f64,
}

impl DialRange {
    pub const MINIMUM: f64 = SLOWEST;

    /// Chega pelo menos a 240, e a mais num monitor mais rápido.
    pub fn for_refresh_rate(refresh_rate: f64) -> Self {
        Self { maximum: ((refresh_rate / 30.0).ceil() * 30.0).max(240.0) }
    }

    fn share(self, fps: f64) -> f32 {
        ((fps - SLOWEST) / (self.maximum - SLOWEST)).clamp(0.0, 1.0) as f32
    }

    /// O FPS inteiro na direção do ponto. `previous` impede o arrasto de pular do fim ao começo pela abertura do anel.
    pub fn fps_at(self, x: f32, y: f32, previous: Option<f64>) -> f64 {
        let angle = (y.atan2(x) - START).rem_euclid(TAU);
        let mut share = if angle <= SWEEP { angle / SWEEP } else if angle < SWEEP + (TAU - SWEEP) / 2.0 { 1.0 } else { 0.0 };
        if let Some(before) = previous.map(|fps| self.share(fps)).filter(|before| (share - before).abs() > 0.5) {
            share = before.round();
        }
        (SLOWEST + f64::from(share) * (self.maximum - SLOWEST)).round()
    }
}

pub fn is_on_ring(x: f32, y: f32) -> bool {
    (INNER..OUTER + 12.0).contains(&x.hypot(y))
}

pub struct DialFace<'a> {
    pub range: DialRange,
    /// `None` sem limite.
    pub limit: Option<f64>,
    pub live_fps: Option<f64>,
    pub caption: &'a str,
    pub caption_color: Color,
    pub shows_focus: bool,
}

pub fn draw_dial(p: &Painter, area: Rect, face: &DialFace) {
    p.fill(area, CANVAS);
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let at = |share: f32, radius: f32| {
        let angle = START + SWEEP * share;
        (cx + angle.cos() * radius, cy + angle.sin() * radius)
    };
    let limit = face.limit.map(|fps| face.range.share(fps));
    for tick in 0..=TICKS {
        let share = tick as f32 / TICKS as f32;
        let is_major = tick % TICKS_PER_MAJOR == 0;
        let color = if limit.is_some_and(|limit| share <= limit) { ACCENT } else { TICK_OFF };
        let (length, width) = if is_major { (MAJOR_TICK, 3.0) } else { (TICK, 2.0) };
        p.line(at(share, OUTER - length), at(share, OUTER), width, color);
    }
    if let Some(limit) = limit {
        let (x, y) = at(limit, KNOB);
        let disc = |radius: f32, color: Color| p.dot(x - radius, y - radius, radius * 2.0, color);
        disc(if face.shows_focus { 17.0 } else { 14.0 }, if face.shows_focus { FOREGROUND } else { CANVAS });
        if face.shows_focus {
            disc(14.0, CANVAS);
        }
        disc(11.0, ACCENT);
        disc(4.0, CANVAS);
    }
    if let Some(fps) = face.live_fps {
        let share = face.range.share(fps);
        p.line(at(share, INNER + 7.0), at(share, INNER + 17.0), 3.0, FOREGROUND);
    }
    if limit.is_none() {
        p.text("Off", Rect::new(cx - INNER, cy - 66.0, INNER * 2.0, 112.0), Font::Limit, FOREGROUND, Align::Center);
    }
    p.text(face.caption, Rect::new(cx - INNER, cy + 44.0, INNER * 2.0, 20.0), Font::Body, face.caption_color, Align::Center);
}

/// O Windows arrasta deslizantes em linha reta: aqui o mouse vira mensagens para a janela, e o teclado fica com ele.
pub unsafe extern "system" fn dial_procedure(dial: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    // SAFETY: só consulta e captura o mouse para um controle vivo desta janela.
    unsafe {
        let tell = |message: u32, lparam: LPARAM| send(GetParent(dial), message, 0, lparam);
        match message {
            WM_ERASEBKGND => return 1,
            WM_MOUSEWHEEL => return 0,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetFocus(dial);
                if tell(DIAL_PRESSED, lparam) != 0 {
                    SetCapture(dial);
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                if GetCapture() == dial {
                    tell(DIAL_DRAGGED, lparam);
                }
                return 0;
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                return 0;
            }
            WM_CAPTURECHANGED => {
                tell(DIAL_RELEASED, 0);
                return 0;
            }
            WM_SETCURSOR => {
                let mut point = POINT::default();
                let mut area = RECT::default();
                GetCursorPos(&mut point);
                ScreenToClient(dial, &mut point);
                GetClientRect(dial, &mut area);
                let scale = area.right as f32 / DIAL;
                let (x, y) = ((point.x - area.right / 2) as f32 / scale, (point.y - area.bottom / 2) as f32 / scale);
                SetCursor(LoadCursorW(std::ptr::null_mut(), if is_on_ring(x, y) { IDC_HAND } else { IDC_ARROW }));
                return 1;
            }
            _ => {}
        }
        // Num deslizante do Windows, para cima diminui; aqui aumenta.
        let wparam = match wparam as u16 {
            _ if message != WM_KEYDOWN => wparam,
            VK_UP => VK_RIGHT as WPARAM,
            VK_DOWN => VK_LEFT as WPARAM,
            VK_PRIOR => VK_NEXT as WPARAM,
            VK_NEXT => VK_PRIOR as WPARAM,
            _ => wparam,
        };
        DefSubclassProc(dial, message, wparam, lparam)
    }
}
