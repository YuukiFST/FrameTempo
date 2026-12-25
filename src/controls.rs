//! Os controles do Windows que a janela usa. São nativos para teclado e leitores de tela funcionarem; só a pintura é nossa.

use crate::layout::Layout;
use crate::paint::{Font, Rect, Theme, invalidate};
use crate::view::ButtonLook;
use crate::win::{from_wide, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const FILTER: u32 = 100;
pub const GAMES: u32 = 101;
pub const ADD: u32 = 102;
pub const RUNNING: u32 = 103;
pub const REMOVE: u32 = 104;
pub const TOGGLE: u32 = 105;
pub const FPS: u32 = 106;
pub const NOTICE_ACTION: u32 = 107;
pub const FIRST_PRESET: u32 = 200;
pub const FIRST_MODE: u32 = 300;

const ROW_HEIGHT: f32 = 34.0;
const EDIT_HEIGHT: f32 = 20.0;
const READOUT_TIPS: [(usize, &str); 3] = [
    (1, "Average of the slowest 1% of recent frames. Close to the FPS means no stutter."),
    (2, "From the moment the game reads your input until the frame is delivered. Does not include the monitor."),
    (3, "Recent frames that came out more than 0.5 ms after their time."),
];

pub struct Controls {
    window: HWND,
    pub filter: HWND,
    pub games: HWND,
    pub fps: HWND,
    pub notice_action: HWND,
    add: HWND,
    running: HWND,
    remove: HWND,
    toggle: HWND,
    presets: Vec<HWND>,
    modes: Vec<HWND>,
    tooltip: HWND,
}

pub fn look_of(id: u32) -> ButtonLook {
    match id {
        ADD => ButtonLook::Primary,
        RUNNING => ButtonLook::OnSidebar,
        NOTICE_ACTION => ButtonLook::OnNotice,
        TOGGLE => ButtonLook::Switch,
        FIRST_MODE.. => ButtonLook::Mode,
        _ => ButtonLook::Plain,
    }
}

impl Controls {
    /// A ordem de criação é a ordem da tecla Tab.
    pub fn create(window: HWND, theme: &Theme, presets: &[(String, bool)], modes: &[&str]) -> Self {
        let button = |text: &str, id: u32, style: i32| create(window, "Button", text, id, style as u32 | WS_TABSTOP);
        let push = |text: &str, id: u32| button(text, id, BS_PUSHBUTTON);
        let list_style = (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_TABSTOP | WS_VSCROLL;
        let controls = Self {
            window,
            filter: create(window, "Edit", "", FILTER, ES_AUTOHSCROLL as u32 | WS_TABSTOP),
            games: create(window, "ListBox", "Games", GAMES, list_style),
            add: push("Add game\u{2026}", ADD),
            running: push("Running now", RUNNING),
            remove: push("Remove", REMOVE),
            toggle: button("Limit FPS", TOGGLE, BS_AUTOCHECKBOX),
            fps: create(window, "Edit", "", FPS, ES_AUTOHSCROLL as u32 | WS_TABSTOP),
            presets: presets.iter().zip(FIRST_PRESET..).map(|((text, _), id)| push(text, id)).collect(),
            modes: modes
                .iter()
                .zip(FIRST_MODE..)
                .map(|(text, id)| create(window, "Button", text, id, BS_AUTORADIOBUTTON as u32 | if id == FIRST_MODE { WS_GROUP | WS_TABSTOP } else { 0 }))
                .collect(),
            notice_action: button("", NOTICE_ACTION, BS_PUSHBUTTON | WS_GROUP as i32),
            tooltip: create_tooltip(window),
        };
        let hint = wide("Filter games");
        send(controls.filter, EM_SETCUEBANNER, 1, hint.as_ptr() as LPARAM);
        for control in [controls.games, controls.tooltip] {
            // SAFETY: o nome do tema termina em zero.
            unsafe { SetWindowTheme(control, wide("DarkMode_Explorer").as_ptr(), null()) };
        }
        controls.add_tip(controls.running, 0, "Add a game that is already running");
        for (control, _) in controls.presets.iter().zip(presets).filter(|(_, (_, is_refresh_rate))| *is_refresh_rate) {
            controls.add_tip(*control, 0, "Your monitor's refresh rate");
        }
        for (index, tip) in READOUT_TIPS {
            controls.add_tip(null_mut(), index, tip);
        }
        controls.change_theme(theme);
        controls
    }

    pub fn change_theme(&self, theme: &Theme) {
        for control in [self.filter, self.games, self.fps] {
            send(control, WM_SETFONT, theme.font(Font::Body) as WPARAM, 1);
        }
        send(self.games, LB_SETITEMHEIGHT, 0, (ROW_HEIGHT * theme.scale).round() as LPARAM);
        send(self.tooltip, TTM_SETMAXTIPWIDTH, 0, (300.0 * theme.scale) as LPARAM);
    }

    pub fn arrange(&self, layout: &Layout, theme: &Theme, is_connected: bool, is_removable: bool) {
        let place = |control: HWND, area: Rect, is_visible: bool| {
            let area = area.to_pixels(theme.scale);
            let show = if is_visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            // SAFETY: só move um controle desta janela.
            unsafe { SetWindowPos(control, null_mut(), area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOZORDER | SWP_NOACTIVATE | show) };
        };
        let edit = |area: Rect| Rect::new(area.x + 10.0, area.y + (area.h - EDIT_HEIGHT) / 2.0, area.w - 18.0, EDIT_HEIGHT);
        place(self.filter, edit(layout.filter), true);
        place(self.games, layout.games, true);
        place(self.add, layout.add, true);
        place(self.running, layout.running, true);
        place(self.remove, layout.remove, is_removable);
        place(self.toggle, layout.toggle, is_connected);
        place(self.fps, edit(layout.fps), is_connected);
        for (&control, &area) in self.presets.iter().zip(&layout.presets).chain(self.modes.iter().zip(&layout.modes)) {
            place(control, area, is_connected);
        }
        place(self.notice_action, layout.notice_action, layout.notice_action.w > 0.0);
        for control in [self.filter, self.add, self.running] {
            enable(control, is_connected);
        }
        for (index, _) in READOUT_TIPS {
            let mut tool = self.tool(null_mut(), index);
            tool.rect = layout.readout(index).to_pixels(theme.scale);
            send(self.tooltip, TTM_NEWTOOLRECTW, 0, (&raw const tool) as LPARAM);
        }
    }

    pub fn show_settings(&self, is_limited: bool, fps: &str, mode: Option<usize>) {
        send(self.toggle, BM_SETCHECK, usize::from(is_limited), 0);
        for &control in self.presets.iter().chain([&self.fps]) {
            enable(control, is_limited);
        }
        self.set_text(self.fps, fps);
        for (i, &control) in self.modes.iter().enumerate() {
            send(control, BM_SETCHECK, usize::from(mode == Some(i)), 0);
        }
    }

    pub fn fill_list(&self, titles: &[&str], selected: Option<usize>) {
        send(self.games, WM_SETREDRAW, 0, 0);
        send(self.games, LB_RESETCONTENT, 0, 0);
        for title in titles {
            send(self.games, LB_ADDSTRING, 0, wide(title).as_ptr() as LPARAM);
        }
        // LB_SETCURSEL com -1 (tudo em um) desfaz a seleção.
        send(self.games, LB_SETCURSEL, selected.unwrap_or(usize::MAX), 0);
        send(self.games, WM_SETREDRAW, 1, 0);
        invalidate(self.games, None);
    }

    pub fn has_focus(&self, control: HWND) -> bool {
        // SAFETY: só consulta a thread atual.
        unsafe { GetFocus() == control }
    }

    pub fn text(&self, control: HWND) -> String {
        text_of(control)
    }

    pub fn set_text(&self, control: HWND, text: &str) {
        // SAFETY: o texto termina em zero e é copiado pelo controle.
        unsafe { SetWindowTextW(control, wide(text).as_ptr()) };
    }

    /// O tamanho útil da janela, em DIPs.
    pub fn client_size(&self, window: HWND, scale: f32) -> (f32, f32) {
        let mut area = RECT::default();
        // SAFETY: a área vive até o fim da chamada.
        unsafe { GetClientRect(window, &mut area) };
        (area.right as f32 / scale, area.bottom as f32 / scale)
    }

    /// Com `control` nulo, a dica é de uma área da janela, identificada por `index`.
    fn add_tip(&self, control: HWND, index: usize, text: &str) {
        let mut text = wide(text);
        let mut tool = self.tool(control, index);
        tool.lpszText = text.as_mut_ptr();
        send(self.tooltip, TTM_ADDTOOLW, 0, (&raw const tool) as LPARAM);
    }

    fn tool(&self, control: HWND, index: usize) -> TTTOOLINFOW {
        let is_control = !control.is_null();
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_SUBCLASS | if is_control { TTF_IDISHWND } else { 0 },
            hwnd: self.window,
            uId: if is_control { control as usize } else { index },
            rect: RECT::default(),
            hinst: null_mut(),
            lpszText: null_mut(),
            lParam: 0,
            lpReserved: null_mut(),
        }
    }
}

pub fn send(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    // SAFETY: quem passa um ponteiro em `lparam` o mantém vivo durante a chamada, que é síncrona.
    unsafe { SendMessageW(window, message, wparam, lparam) }
}

pub fn text_of(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: o tamanho informado é o do vetor.
    unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    from_wide(&buffer)
}

fn enable(control: HWND, is_enabled: bool) {
    // SAFETY: só muda um controle desta janela.
    unsafe { EnableWindow(control, i32::from(is_enabled)) };
}

fn create(window: HWND, class: &str, text: &str, id: u32, style: u32) -> HWND {
    // SAFETY: os textos terminam em zero e são copiados; o identificador viaja no lugar do menu.
    unsafe {
        CreateWindowExW(0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | style, 0, 0, 0, 0, window, id as usize as HMENU, GetModuleHandleW(null()), null())
    }
}

fn create_tooltip(window: HWND) -> HWND {
    // SAFETY: a dica pertence à janela e é destruída com ela.
    unsafe {
        CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, null(), WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX, 0, 0, 0, 0, window, null_mut(), GetModuleHandleW(null()), null())
    }
}
