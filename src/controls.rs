//! Os controles do Windows que a janela usa. São nativos para teclado e leitores de tela funcionarem; só a pintura é nossa.

use crate::buttons::ButtonLook;
use crate::dial::{DialRange, dial_procedure};
use crate::layout::{Layout, ROW_HEIGHT};
use crate::paint::{Font, Rect, Theme, invalidate};
use crate::win::{from_wide, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const GAMES: u32 = 101;
pub const ADD: u32 = 102;
pub const REMOVE: u32 = 104;
pub const TOGGLE: u32 = 105;
pub const FPS: u32 = 106;
pub const NOTICE_ACTION: u32 = 107;
pub const DIAL_ID: u32 = 108;
pub const FIRST_MODE: u32 = 300;

const LATENCY_TIP: &str = "From the moment the game reads your input until the frame is delivered. Does not include the monitor.";
const LATENCY_READOUT: usize = 2;
/// O `windows-sys` não tem esta: é a primeira mensagem livre das classes de controle.
const TBM_GETPOS: u32 = WM_USER;
/// "1000.555"
const LONGEST_LIMIT: usize = 8;
/// Mais que isto não cabe no mostrador com a letra grande.
const LARGE_LIMIT_LENGTH: i32 = 4;

pub struct Controls {
    window: HWND,
    pub games: HWND,
    pub fps: HWND,
    pub dial: HWND,
    pub notice_action: HWND,
    add: HWND,
    remove: HWND,
    toggle: HWND,
    modes: Vec<HWND>,
    tooltip: HWND,
}

pub fn look_of(id: u32) -> ButtonLook {
    match id {
        ADD => ButtonLook::Add,
        REMOVE => ButtonLook::Remove,
        NOTICE_ACTION => ButtonLook::OnNotice,
        TOGGLE => ButtonLook::Switch,
        _ => ButtonLook::Mode,
    }
}

impl Controls {
    /// A ordem de criação é a da tecla Tab, e o que vem antes fica por cima: o número e a chave cobrem o mostrador.
    pub fn create(window: HWND, theme: &Theme, modes: &[(&str, &str)]) -> Self {
        let button = |text: &str, id: u32, style: i32| create(window, "Button", text, id, style as u32 | WS_TABSTOP);
        let push = |text: &str, id: u32| button(text, id, BS_PUSHBUTTON);
        let list_style = (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_TABSTOP;
        let controls = Self {
            window,
            games: named(window, "ListBox", "Games", GAMES, list_style),
            add: push("Add game", ADD),
            remove: push("Remove from the list", REMOVE),
            fps: named(window, "Edit", "FPS limit", FPS, (ES_AUTOHSCROLL | ES_CENTER) as u32 | WS_TABSTOP),
            toggle: button("Limit the FPS", TOGGLE, BS_AUTOCHECKBOX),
            dial: named(window, "msctls_trackbar32", "FPS limit dial", DIAL_ID, TBS_NOTICKS | WS_TABSTOP | WS_CLIPSIBLINGS),
            modes: modes
                .iter()
                .zip(FIRST_MODE..)
                .map(|((text, _), id)| create(window, "Button", text, id, BS_AUTORADIOBUTTON as u32 | if id == FIRST_MODE { WS_GROUP | WS_TABSTOP } else { 0 }))
                .collect(),
            notice_action: button("", NOTICE_ACTION, BS_PUSHBUTTON | WS_GROUP as i32),
            tooltip: create_tooltip(window),
        };
        // SAFETY: as funções vivem até o fim do processo, e o nome do tema termina em zero.
        unsafe {
            SetWindowSubclass(controls.games, Some(scroll_rail), 0, 0);
            SetWindowSubclass(controls.dial, Some(dial_procedure), 0, 0);
            SetWindowTheme(controls.tooltip, wide("DarkMode_Explorer").as_ptr(), null());
        }
        send(controls.fps, EM_LIMITTEXT, LONGEST_LIMIT, 0);
        controls.add_tip(null_mut(), LATENCY_READOUT, LATENCY_TIP);
        controls.add_tip(controls.games, 0, "");
        controls.add_tip(controls.add, 0, "Add game");
        controls.add_tip(controls.remove, 0, "Remove from the list");
        for (&control, (_, description)) in controls.modes.iter().zip(modes) {
            controls.add_tip(control, 0, description);
        }
        controls.change_theme(theme);
        controls
    }

    pub fn change_theme(&self, theme: &Theme) {
        send(self.games, LB_SETITEMHEIGHT, 0, (ROW_HEIGHT * theme.scale).round() as LPARAM);
        send(self.tooltip, TTM_SETMAXTIPWIDTH, 0, (300.0 * theme.scale) as LPARAM);
    }

    pub fn arrange(&self, layout: &Layout, theme: &Theme, is_connected: bool, is_limited: bool, is_removable: bool, is_live: bool) {
        self.place(self.games, layout.games, theme, true);
        self.place(self.add, layout.add, theme, true);
        self.place(self.remove, layout.remove, theme, is_removable);
        self.place(self.toggle, layout.toggle, theme, is_connected);
        self.place(self.dial, layout.dial, theme, is_connected);
        self.place_limit(layout, theme, is_connected && is_limited);
        for (&control, &area) in self.modes.iter().zip(&layout.modes) {
            self.place(control, area, theme, is_connected);
        }
        self.place(self.notice_action, layout.notice_action, theme, layout.notice_action.w > 0.0);
        enable(self.add, is_connected);
        let mut tool = self.tool(null_mut(), LATENCY_READOUT);
        tool.rect = if is_live { layout.readout(LATENCY_READOUT).to_pixels(theme.scale) } else { RECT::default() };
        send(self.tooltip, TTM_NEWTOOLRECTW, 0, (&raw const tool) as LPARAM);
    }

    /// O número diminui quando tem casas decimais, para caber no mostrador.
    pub fn place_limit(&self, layout: &Layout, theme: &Theme, is_visible: bool) {
        // SAFETY: só consulta um controle desta janela.
        let length = unsafe { GetWindowTextLengthW(self.fps) };
        let font = if length < LARGE_LIMIT_LENGTH { Font::Limit } else { Font::LongLimit };
        if send(self.fps, WM_GETFONT, 0, 0) != theme.font(font) as isize {
            send(self.fps, WM_SETFONT, theme.font(font) as WPARAM, 1);
            send(self.fps, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as WPARAM, 0);
        }
        self.place(self.fps, layout.fps(theme.line_height(font)), theme, is_visible);
    }

    fn place(&self, control: HWND, area: Rect, theme: &Theme, is_visible: bool) {
        let area = area.to_pixels(theme.scale);
        if !is_visible && self.has_focus(control) {
            self.focus(self.games);
        }
        let show = if is_visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        // SAFETY: só move um controle desta janela.
        unsafe { SetWindowPos(control, null_mut(), area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOZORDER | SWP_NOACTIVATE | show) };
    }

    pub fn show_settings(&self, is_limited: bool, fps: &str, mode: Option<usize>) {
        send(self.toggle, BM_SETCHECK, usize::from(is_limited), 0);
        self.set_text(self.fps, fps);
        for (i, &control) in self.modes.iter().enumerate() {
            send(control, BM_SETCHECK, usize::from(mode == Some(i)), 0);
        }
    }

    pub fn show_on_dial(&self, range: DialRange, fps: f64) {
        send(self.dial, TBM_SETRANGEMIN, 0, DialRange::MINIMUM as LPARAM);
        send(self.dial, TBM_SETRANGEMAX, 0, range.maximum as LPARAM);
        send(self.dial, TBM_SETPAGESIZE, 0, 10);
        send(self.dial, TBM_SETPOS, 0, fps as LPARAM);
        invalidate(self.dial, None);
    }

    pub fn dial_position(&self) -> f64 {
        send(self.dial, TBM_GETPOS, 0, 0) as f64
    }

    pub fn mark_add(&self, is_primary: bool) {
        mark(self.add, is_primary);
    }

    pub fn fill_list(&self, titles: &[&str], selected: usize) {
        send(self.games, WM_SETREDRAW, 0, 0);
        send(self.games, LB_RESETCONTENT, 0, 0);
        for title in titles {
            send(self.games, LB_ADDSTRING, 0, wide(title).as_ptr() as LPARAM);
        }
        send(self.games, LB_SETCURSEL, selected, 0);
        send(self.games, WM_SETREDRAW, 1, 0);
        invalidate(self.games, None);
    }

    /// A dica da faixa é uma só e muda com o ícone sob o mouse.
    pub fn show_game_tip(&self, text: &str) {
        let mut text = wide(text);
        let mut tool = self.tool(self.games, 0);
        tool.lpszText = text.as_mut_ptr();
        send(self.tooltip, TTM_POP, 0, 0);
        send(self.tooltip, TTM_UPDATETIPTEXTW, 0, (&raw const tool) as LPARAM);
    }

    pub fn has_focus(&self, control: HWND) -> bool {
        // SAFETY: só consulta a thread atual.
        unsafe { GetFocus() == control }
    }

    pub fn focus(&self, control: HWND) {
        // SAFETY: só muda o foco entre controles desta janela.
        unsafe { SetFocus(control) };
    }

    pub fn text(&self, control: HWND) -> String {
        text_of(control)
    }

    pub fn set_text(&self, control: HWND, text: &str) {
        // SAFETY: o texto termina em zero e é copiado pelo controle.
        unsafe { SetWindowTextW(control, wide(text).as_ptr()) };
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

/// Botões comuns não guardam destaque, então ele fica no espaço que o Windows reserva a cada janela.
fn mark(button: HWND, is_marked: bool) {
    // SAFETY: os botões padrão não usam esse espaço, e o valor não é um ponteiro.
    let was_marked = unsafe { SetWindowLongPtrW(button, GWLP_USERDATA, isize::from(is_marked)) } != 0;
    if was_marked != is_marked {
        invalidate(button, None);
    }
}

pub fn is_marked(button: HWND) -> bool {
    // SAFETY: só lê o que `mark` guardou.
    let is_highlighted = unsafe { GetWindowLongPtrW(button, GWLP_USERDATA) } != 0;
    is_highlighted || send(button, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}

/// Sem barra de rolagem, que não caberia na faixa, a lista ignora a roda do mouse.
unsafe extern "system" fn scroll_rail(list: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    if message == WM_MOUSEWHEEL {
        let first = send(list, LB_GETTOPINDEX, 0, 0);
        let step = if (wparam >> 16) as i16 > 0 { -1 } else { 1 };
        send(list, LB_SETTOPINDEX, (first + step).max(0) as WPARAM, 0);
        return 0;
    }
    // SAFETY: repassa a mensagem como chegou.
    unsafe { DefSubclassProc(list, message, wparam, lparam) }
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

/// Campos e listas não têm nome próprio: leitores de tela usam o do rótulo criado logo antes, mesmo escondido.
fn named(window: HWND, class: &str, name: &str, id: u32, style: u32) -> HWND {
    create(window, "Static", name, 0, 0);
    create(window, class, "", id, style)
}

fn create_tooltip(window: HWND) -> HWND {
    // SAFETY: a dica pertence à janela e é destruída com ela.
    unsafe {
        CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, null(), WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX, 0, 0, 0, 0, window, null_mut(), GetModuleHandleW(null()), null())
    }
}
