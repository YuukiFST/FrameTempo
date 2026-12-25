//! O mostrador que escolhe o limite: um controle deslizante do Windows, com teclado e leitor de tela, pintado e
//! arrastado em círculo.

use crate::controls::send;
use crate::layout::DIAL;
use crate::paint::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_DOWN, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};
use windows_sys::Win32::UI::Shell::DefSubclassProc;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Mensagens que o mostrador manda à janela; o ponto vai em `lparam`, em pixels do mostrador.
pub const DIAL_PRESSED: u32 = WM_APP + 1;
pub const DIAL_DRAGGED: u32 = WM_APP + 2;
pub const DIAL_RELEASED: u32 = WM_APP + 3;

/// Em graus: o anel começa embaixo à esquerda e deixa livre o quarto de baixo.
const START: f32 = 135.0;
const SWEEP: f32 = 270.0;
const RADIUS: f32 = 138.0;
const THICKNESS: f32 = 16.0;
/// O anel fino do FPS real, por dentro do anel do limite.
const LIVE_RADIUS: f32 = 121.0;
const LABEL_RADIUS: f32 = 166.0;
/// Dentro deste raio fica o número, que se edita em vez de arrastar.
const INNER: f32 = 116.0;
const SLOWEST: f64 = 30.0;
/// Quantos trechos iguais as marcas dividem o anel, sempre em múltiplos de 30.
const SECTIONS: u32 = 7;

#[derive(Clone, Copy)]
pub struct DialRange {
    pub maximum: f64,
}

impl DialRange {
    pub const MINIMUM: f64 = SLOWEST;

    /// De 30 a 240, ou até o primeiro fim de escala que alcance `fps`: 450, 660, 870 ou 1080.
    pub fn reaching(fps: f64) -> Self {
        let section = SLOWEST * f64::from(SECTIONS);
        Self { maximum: SLOWEST + section * ((fps - SLOWEST) / section).ceil().max(1.0) }
    }

    fn share(self, fps: f64) -> f32 {
        ((fps - SLOWEST) / (self.maximum - SLOWEST)).clamp(0.0, 1.0) as f32
    }

    /// O FPS inteiro na direção do ponto. `previous` impede o arrasto de pular do fim ao começo pela abertura do anel.
    pub fn fps_at(self, x: f32, y: f32, previous: Option<f64>) -> f64 {
        let angle = (y.atan2(x).to_degrees() - START).rem_euclid(360.0);
        let mut share = if angle <= SWEEP { angle / SWEEP } else if angle < (SWEEP + 360.0) / 2.0 { 1.0 } else { 0.0 };
        if let Some(before) = previous.map(|fps| self.share(fps)).filter(|before| (share - before).abs() > 0.5) {
            share = before.round();
        }
        (SLOWEST + f64::from(share) * (self.maximum - SLOWEST)).round()
    }
}

pub fn is_on_ring(x: f32, y: f32) -> bool {
    (INNER..RADIUS + 20.0).contains(&x.hypot(y))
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
    let center = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let (cx, cy) = center;
    let at = |share: f32, radius: f32| {
        let angle = (START + SWEEP * share).to_radians();
        (cx + angle.cos() * radius, cy + angle.sin() * radius)
    };
    p.arc(center, RADIUS, (START, SWEEP), THICKNESS, RING);
    for section in 0..=SECTIONS {
        let share = section as f32 / SECTIONS as f32;
        let (x, y) = at(share, LABEL_RADIUS);
        let fps = SLOWEST + f64::from(section) * (face.range.maximum - SLOWEST) / f64::from(SECTIONS);
        p.text(&format!("{fps:.0}"), Rect::new(x - 20.0, y - 10.0, 40.0, 20.0), Font::Small, MUTED, Align::Center);
    }
    if let Some(fps) = face.live_fps {
        p.arc(center, LIVE_RADIUS, (START, (SWEEP * face.range.share(fps)).max(0.5)), 3.0, FOREGROUND);
    }
    if let Some(limit) = face.limit.map(|fps| face.range.share(fps)) {
        p.arc(center, RADIUS, (START, (SWEEP * limit).max(0.1)), THICKNESS, ACCENT);
        let (x, y) = at(limit, RADIUS);
        let disc = |radius: f32, color: Color| p.dot(x - radius, y - radius, radius * 2.0, color);
        if face.shows_focus {
            disc(21.0, ACCENT);
            disc(18.5, CANVAS);
        }
        disc(15.0, FOREGROUND);
        disc(5.0, CANVAS);
    } else {
        p.text("Off", Rect::new(cx - INNER, cy - 66.0, INNER * 2.0, 112.0), Font::Limit, FOREGROUND, Align::Center);
    }
    p.text(face.caption, Rect::new(cx - 100.0, cy + 46.0, 200.0, 20.0), Font::Body, face.caption_color, Align::Center);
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
