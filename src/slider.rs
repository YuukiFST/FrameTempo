//! A game's row: a Windows slider, with keyboard and screen reader support, painted as a strip that the game's
//! icon drags along. Dragging to the start removes the limit.

use crate::controls::send;
use crate::layout::{ICON, PILL};
use crate::paint::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_DELETE, VK_DOWN, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};
use windows_sys::Win32::UI::Shell::DefSubclassProc;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Messages the row sends to the window, with the control's identifier in `wparam` and x, in pixels, in `lparam`.
pub const SLIDER_PRESSED: u32 = WM_APP + 1;
pub const SLIDER_DRAGGED: u32 = WM_APP + 2;
pub const SLIDER_RELEASED: u32 = WM_APP + 3;
pub const SLIDER_REMOVED: u32 = WM_APP + 4;

pub const RADIUS: f32 = 12.0;
const SLOWEST: f64 = 30.0;
const SECTION: f64 = 210.0;
/// The whole icon fits before the lowest limit.
const START: f32 = 44.0;
const END: f32 = PILL.0 - 4.0;
/// Releasing before this point turns the limit off.
const OFF_BEFORE: f32 = START - 8.0;
const GRID: &str = "\u{E80A}";

/// The scale of the rows, the same in all of them so limits can be compared.
#[derive(Clone, Copy, PartialEq)]
pub struct SliderRange {
    pub maximum: f64,
}

impl SliderRange {
    /// The control position that means no limit.
    pub const OFF: f64 = SLOWEST - 1.0;

    /// From 30 to 240, or up to the first end of scale that reaches `fps`: 450, 660, 870 or 1080.
    pub fn reaching(fps: f64) -> Self {
        Self { maximum: SLOWEST + SECTION * ((fps - SLOWEST) / SECTION).ceil().max(1.0) }
    }

    fn x_of(self, fps: f64) -> f32 {
        let share = ((fps - SLOWEST) / (self.maximum - SLOWEST)).clamp(0.0, 1.0) as f32;
        START + share * (END - START)
    }

    /// The whole FPS at `x`, or 0 at the start of the row.
    pub fn fps_at(self, x: f32) -> f64 {
        if x < OFF_BEFORE {
            return 0.0;
        }
        let share = f64::from(((x - START) / (END - START)).clamp(0.0, 1.0));
        (SLOWEST + share * (self.maximum - SLOWEST)).round()
    }
}

pub struct SliderFace<'a> {
    pub range: SliderRange,
    /// 0 without a limit.
    pub fps: f64,
    pub title: &'a str,
    /// `None` on the row for all other games, which gets a generic glyph.
    pub icon: Option<GameIcon>,
    pub is_global: bool,
    /// The FPS values the game went through in the last few seconds.
    pub recent_fps: &'a [u32],
    pub has_error: bool,
    pub is_selected: bool,
    pub shows_focus: bool,
}

pub fn draw_slider(p: &Painter, area: Rect, face: &SliderFace) {
    p.fill(area, CANVAS);
    p.round(area, RADIUS, ROW);
    let tint = face.icon.map_or(NEUTRAL_TINT, |icon| icon.tint);
    let line = (face.fps > 0.0).then(|| face.range.x_of(face.fps));
    if let Some(x) = line {
        let at = |x: f32| (x / area.w).clamp(0.0, 1.0);
        p.gradient(area, RADIUS, &[(0.0, tint.alpha(0.08)), (at(x * 0.7), tint.alpha(0.40)), (at(x), tint.alpha(0.82)), (at(x + 0.01), tint.alpha(0.0)), (1.0, tint.alpha(0.0))]);
        for &fps in face.recent_fps {
            p.fill_soft(Rect::new(area.x + face.range.x_of(f64::from(fps)) - 4.0, area.y + 31.0, 1.5, 8.0), LIGHT.alpha(0.38));
        }
        draw_light(p, area.x + x, area);
    }
    p.ring(area, RADIUS, 1.0, if face.is_selected { EDGE_SELECTED } else { EDGE });
    if face.shows_focus {
        p.ring(area, RADIUS, 2.0, LIGHT);
    }

    let icon_x = area.x + line.map_or(8.0, |x| x - ICON - 8.0);
    let icon = Rect::new(icon_x, area.y + (area.h - ICON) / 2.0, ICON, ICON);
    match face.icon {
        Some(game) => p.icon(game.handle, icon),
        None if face.is_global => p.text(GRID, icon, Font::Icon, FOREGROUND, Align::Center),
        None => {
            p.round(icon, 7.0, TILE);
            p.text(&initials(face.title), icon, Font::BodyStrong, FOREGROUND, Align::Center);
        }
    }

    let (title, color) = if face.has_error { ("Enter 1 to 1000", DANGER) } else { (face.title, if line.is_some() { FOREGROUND } else { MUTED }) };
    let before = Rect { x: area.x + 12.0, w: icon.x - area.x - 20.0, ..area };
    let after_x = line.map_or(icon.right() + 10.0, |x| area.x + x + 12.0);
    let after = Rect { x: after_x, w: area.right() - after_x - 8.0, ..area };
    let width = p.theme.text_width(title, Font::Body);
    let place = if line.is_some() && (width <= before.w || before.w > after.w) { before } else { after };
    p.text(title, place, Font::Body, color, Align::Left);
}

/// The limit is a line of light: a wide, faint glow with a thin core.
fn draw_light(p: &Painter, x: f32, area: Rect) {
    const REACH: f32 = 12.0;
    let glow = Rect::new(x - REACH, area.y + 6.0, 2.0 * REACH, area.h - 12.0);
    let clear = GLOW.alpha(0.0);
    p.gradient(glow, REACH, &[(0.0, clear), (0.3, GLOW.alpha(0.06)), (0.5, GLOW.alpha(0.5)), (0.7, GLOW.alpha(0.06)), (1.0, clear)]);
    p.round(Rect::new(x - 1.0, area.y + 8.0, 2.0, area.h - 16.0), 1.0, LIGHT);
}

/// The first two capitals of the name, or the first two letters when there are none.
fn initials(title: &str) -> String {
    let capitals: String = title.chars().filter(|c| c.is_uppercase()).take(2).collect();
    if capitals.chars().count() == 2 { capitals } else { title.chars().take(2).collect::<String>().to_uppercase() }
}

/// The Windows slider jumps by a page on click: here the mouse becomes messages to the window, and the keyboard stays with it.
pub unsafe extern "system" fn slider_procedure(slider: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    // SAFETY: only queries and captures the mouse for a live control of this window.
    unsafe {
        let tell = |message: u32| send(GetParent(slider), message, GetDlgCtrlID(slider) as WPARAM, lparam);
        match message {
            WM_ERASEBKGND => return 1,
            WM_MOUSEWHEEL => return send(GetParent(slider), message, wparam, lparam),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetFocus(slider);
                tell(SLIDER_PRESSED);
                SetCapture(slider);
                return 0;
            }
            WM_MOUSEMOVE => {
                if GetCapture() == slider {
                    tell(SLIDER_DRAGGED);
                }
                return 0;
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                return 0;
            }
            WM_CAPTURECHANGED => {
                tell(SLIDER_RELEASED);
                return 0;
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZEWE));
                return 1;
            }
            WM_KEYDOWN if wparam as u16 == VK_DELETE => {
                // Removing destroys this control, so the message has to wait for this one to finish.
                PostMessageW(GetParent(slider), SLIDER_REMOVED, GetDlgCtrlID(slider) as WPARAM, 0);
                return 0;
            }
            _ => {}
        }
        // In a Windows slider, up decreases; here it increases.
        let wparam = match wparam as u16 {
            _ if message != WM_KEYDOWN => wparam,
            VK_UP => VK_RIGHT as WPARAM,
            VK_DOWN => VK_LEFT as WPARAM,
            VK_PRIOR => VK_NEXT as WPARAM,
            VK_NEXT => VK_PRIOR as WPARAM,
            _ => wparam,
        };
        DefSubclassProc(slider, message, wparam, lparam)
    }
}
