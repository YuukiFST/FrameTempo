//! A moldura da janela: sem a barra de título do Windows, com os botões de minimizar e fechar desenhados por nós.

use crate::paint::*;
use std::cell::Cell;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// A largura é fixa; a altura segue o conteúdo.
pub const WIDTH: f32 = 380.0;
pub const CAPTION_HEIGHT: f32 = 38.0;
const BUTTON_WIDTH: f32 = 40.0;
const BUTTON_HEIGHT: f32 = 32.0;
/// Do mais à esquerda ao mais à direita: o que o Windows entende por cada botão, o comando e o desenho.
const BUTTONS: [(u32, u32, &str); 2] = [(HTMINBUTTON, SC_MINIMIZE, "\u{E921}"), (HTCLOSE, SC_CLOSE, "\u{E8BB}")];
const BUTTONS_LEFT: f32 = WIDTH - BUTTON_WIDTH * BUTTONS.len() as f32;

thread_local! {
    static HOVERED: Cell<u32> = const { Cell::new(0) };
    static PRESSED: Cell<u32> = const { Cell::new(0) };
}

/// Tira a barra de título já criada; a margem existe porque sem ela a janela perde também a sombra.
pub fn remove_title_bar(window: HWND) {
    let margins = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 1 };
    // SAFETY: a estrutura vive até o fim da chamada.
    unsafe {
        DwmExtendFrameIntoClientArea(window, &margins);
        SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn resize(window: HWND, height: f32, scale: f32) {
    let pixels = |dips: f32| (dips * scale).round() as i32;
    // SAFETY: só muda o tamanho da janela.
    unsafe { SetWindowPos(window, std::ptr::null_mut(), 0, 0, pixels(WIDTH), pixels(height), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

fn button_area(index: usize) -> Rect {
    Rect::new(BUTTONS_LEFT + BUTTON_WIDTH * index as f32, 0.0, BUTTON_WIDTH, BUTTON_HEIGHT)
}

pub fn draw_frame_buttons(p: &Painter) {
    for (index, (part, _, glyph)) in BUTTONS.into_iter().enumerate() {
        let area = button_area(index);
        let is_hovered = HOVERED.get() == part;
        if is_hovered {
            p.fill(area, if part == HTCLOSE { CLOSE_HOVER } else { HOVER });
        }
        p.text(glyph, area, Font::FrameIcon, if is_hovered { FOREGROUND } else { MUTED }, Align::Center);
    }
}

/// `None` quando a mensagem não é da moldura.
pub fn frame_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, scale: f32) -> Option<LRESULT> {
    let part = wparam as u32;
    match message {
        // A área útil passa a ser a janela inteira.
        WM_NCCALCSIZE if wparam != 0 => Some(0),
        WM_NCHITTEST => Some(part_at(window, lparam, scale) as LRESULT),
        WM_NCMOUSEMOVE => {
            hover(window, part, scale);
            None
        }
        WM_NCMOUSELEAVE => {
            hover(window, 0, scale);
            PRESSED.set(0);
            None
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if command_of(part).is_some() => {
            PRESSED.set(part);
            Some(0)
        }
        WM_NCLBUTTONUP if command_of(part).is_some() => {
            if PRESSED.replace(0) == part {
                hover(window, 0, scale);
                // SAFETY: a mensagem não leva ponteiros.
                unsafe { PostMessageW(window, WM_SYSCOMMAND, command_of(part)? as WPARAM, 0) };
            }
            Some(0)
        }
        _ => None,
    }
}

fn command_of(part: u32) -> Option<u32> {
    BUTTONS.iter().find(|(button, ..)| *button == part).map(|(_, command, _)| *command)
}

fn part_at(window: HWND, lparam: LPARAM, scale: f32) -> u32 {
    let mut point = POINT { x: i32::from(lparam as i16), y: i32::from((lparam >> 16) as i16) };
    // SAFETY: o ponto vive até o fim da chamada.
    unsafe { ScreenToClient(window, &mut point) };
    let (x, y) = (point.x as f32 / scale, point.y as f32 / scale);
    match (0..BUTTONS.len()).find(|&index| button_area(index).contains(x, y)) {
        Some(index) => BUTTONS[index].0,
        None if y < CAPTION_HEIGHT => HTCAPTION,
        None => HTCLIENT,
    }
}

fn hover(window: HWND, part: u32, scale: f32) {
    if HOVERED.replace(part) == part {
        return;
    }
    let area: RECT = Rect::new(BUTTONS_LEFT, 0.0, WIDTH - BUTTONS_LEFT, BUTTON_HEIGHT).to_pixels(scale);
    invalidate(window, Some(area));
    if part != 0 {
        let mut request = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: window, dwHoverTime: 0 };
        // SAFETY: a estrutura vive até o fim da chamada.
        unsafe { TrackMouseEvent(&mut request) };
    }
}
