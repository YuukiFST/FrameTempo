//! The Windows controls the window uses. They are native so the keyboard and screen readers work; only the painting is ours.

use crate::buttons::ButtonLook;
use crate::layout::Layout;
use crate::paint::{Font, Rect, Theme, invalidate};
use crate::slider::{SliderRange, slider_procedure};
use crate::win::{from_wide, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::SetWindowSubclass;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const ADD: u32 = 102;
pub const MODE: u32 = 103;
pub const NOTICE_ACTION: u32 = 107;
/// Row `i` has the slider `FIRST_SLIDER + i` and the number `FIRST_NUMBER + i`.
pub const FIRST_SLIDER: u32 = 1000;
pub const FIRST_NUMBER: u32 = 20_000;
/// The number text of a game without a limit.
pub const OFF: &str = "Off";
pub const ADD_LABEL: &str = "Add game";
/// `windows-sys` lacks this one: it is the first free message of the control classes.
const TBM_GETPOS: u32 = WM_USER;
/// "1000.555"
const LONGEST_LIMIT: usize = 8;
/// Anything longer does not fit beside the row in the large font.
const LARGE_LIMIT_LENGTH: usize = 5;

struct RowControls {
    /// The text screen readers use as the name of both controls.
    names: [HWND; 2],
    slider: HWND,
    number: HWND,
}

pub struct Controls {
    window: HWND,
    rows: Vec<RowControls>,
    pub add: HWND,
    pub mode: HWND,
    notice_action: HWND,
}

pub fn look_of(id: u32) -> ButtonLook {
    match id {
        ADD => ButtonLook::Add,
        MODE => ButtonLook::Mode,
        _ => ButtonLook::OnNotice,
    }
}

impl Controls {
    pub fn create(window: HWND) -> Self {
        let button = |text: &str, id: u32| create(window, "Button", text, id, BS_PUSHBUTTON as u32 | WS_TABSTOP);
        Self { window, rows: Vec::new(), notice_action: button("", NOTICE_ACTION), add: button(ADD_LABEL, ADD), mode: button("", MODE) }
    }

    /// Keeps one row of controls per title, reusing the ones that already exist.
    pub fn name_rows(&mut self, titles: &[&str]) {
        for row in self.rows.drain(titles.len().min(self.rows.len())..) {
            for control in [row.names[0], row.slider, row.names[1], row.number] {
                // SAFETY: the windows belong to this thread and leave the list here.
                unsafe { DestroyWindow(control) };
            }
        }
        for index in self.rows.len()..titles.len() {
            self.rows.push(self.create_row(index as u32));
        }
        for (row, title) in self.rows.iter().zip(titles) {
            set_text(row.names[0], title);
            set_text(row.names[1], &format!("{title} FPS limit"));
        }
        // The Tab key follows the window order: first the games, then the notice and the footer.
        for button in [self.notice_action, self.add, self.mode] {
            // SAFETY: only changes the order of this window's controls.
            unsafe { SetWindowPos(button, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
    }

    fn create_row(&self, index: u32) -> RowControls {
        let name = || create(self.window, "Static", "", 0, 0);
        let first_name = name();
        let slider = create(self.window, "msctls_trackbar32", "", FIRST_SLIDER + index, TBS_NOTICKS | WS_TABSTOP);
        let second_name = name();
        let number = create(self.window, "Edit", "", FIRST_NUMBER + index, (ES_AUTOHSCROLL | ES_RIGHT) as u32 | WS_TABSTOP);
        // SAFETY: the function lives until the process ends.
        unsafe { SetWindowSubclass(slider, Some(slider_procedure), 0, 0) };
        send(number, EM_LIMITTEXT, LONGEST_LIMIT, 0);
        send(slider, TBM_SETPAGESIZE, 0, 10);
        RowControls { names: [first_name, second_name], slider, number }
    }

    pub fn arrange(&self, layout: &Layout, theme: &Theme) {
        for (row, place) in self.rows.iter().zip(&layout.rows) {
            let Some(place) = place else {
                self.place(row.slider, None, theme);
                self.place(row.number, None, theme);
                continue;
            };
            self.place(row.slider, Some(place.pill), theme);
            let is_large = send(row.number, WM_GETFONT, 0, 0) == theme.font(Font::Number) as isize;
            let height = theme.line_height(if is_large { Font::Number } else { Font::Body });
            self.place(row.number, Some(Rect { y: place.number.y + (place.number.h - height) / 2.0, h: height, ..place.number }), theme);
        }
        let has_games = !self.rows.is_empty();
        self.place(self.add, has_games.then_some(layout.add), theme);
        self.place(self.mode, has_games.then_some(layout.mode), theme);
        self.place(self.notice_action, (layout.notice_action.w > 0.0).then_some(layout.notice_action), theme);
    }

    fn place(&self, control: HWND, area: Option<Rect>, theme: &Theme) {
        let show = if area.is_some() { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        let area = area.unwrap_or_default().to_pixels(theme.scale);
        // SAFETY: only moves a control of this window.
        unsafe { SetWindowPos(control, null_mut(), area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOZORDER | SWP_NOACTIVATE | show) };
    }

    /// `fps` is 0 without a limit.
    pub fn show_limit(&self, index: usize, range: SliderRange, fps: f64, text: &str, theme: &Theme) {
        let row = &self.rows[index];
        send(row.slider, TBM_SETRANGEMIN, 0, SliderRange::OFF as LPARAM);
        send(row.slider, TBM_SETRANGEMAX, 0, range.maximum as LPARAM);
        send(row.slider, TBM_SETPOS, 0, if fps > 0.0 { fps } else { SliderRange::OFF } as LPARAM);
        if text_of(row.number) != text {
            set_text(row.number, text);
        }
        let font = theme.font(if fps > 0.0 && text.len() <= LARGE_LIMIT_LENGTH { Font::Number } else { Font::Body });
        if send(row.number, WM_GETFONT, 0, 0) != font as isize {
            send(row.number, WM_SETFONT, font as WPARAM, 1);
            send(row.number, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as WPARAM, 0);
        }
        invalidate(row.slider, None);
    }

    /// The FPS the keyboard left in the control, or 0 at the start.
    pub fn slider_fps(&self, index: usize) -> f64 {
        let position = send(self.rows[index].slider, TBM_GETPOS, 0, 0) as f64;
        if position <= SliderRange::OFF { 0.0 } else { position }
    }

    pub fn number_text(&self, index: usize) -> String {
        text_of(self.rows[index].number)
    }

    pub fn invalidate_row(&self, index: usize) {
        if let Some(row) = self.rows.get(index) {
            invalidate(row.slider, None);
        }
    }

    pub fn focus_row(&self, index: usize) {
        if let Some(row) = self.rows.get(index) {
            // SAFETY: only moves the focus between controls of this window.
            unsafe { SetFocus(row.slider) };
        }
    }

    pub fn is_editing(&self, index: usize) -> bool {
        // SAFETY: only queries the current thread.
        self.rows.get(index).is_some_and(|row| unsafe { GetFocus() } == row.number)
    }

    pub fn label_mode(&self, text: &str) {
        set_text(self.mode, text);
        invalidate(self.mode, None);
    }

    pub fn label_notice_action(&self, text: &str) {
        set_text(self.notice_action, text);
        invalidate(self.notice_action, None);
    }
}

pub fn send(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    // SAFETY: callers that pass a pointer in `lparam` keep it alive during the call, which is synchronous.
    unsafe { SendMessageW(window, message, wparam, lparam) }
}

pub fn text_of(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: the size given is the array's.
    unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    from_wide(&buffer)
}

fn set_text(control: HWND, text: &str) {
    // SAFETY: the text ends in zero and is copied by the control.
    unsafe { SetWindowTextW(control, wide(text).as_ptr()) };
}

fn create(window: HWND, class: &str, text: &str, id: u32, style: u32) -> HWND {
    // SAFETY: the texts end in zero and are copied; the identifier travels in the menu's place.
    unsafe {
        CreateWindowExW(0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | style, 0, 0, 0, 0, window, id as usize as HMENU, GetModuleHandleW(null()), null())
    }
}
