//! A janela principal: recebe as mensagens do Windows e as entrega ao `App`.

use crate::app::{App, MODES, format_fps};
use crate::buttons::{ButtonState, draw_button};
use crate::controls::*;
use crate::paint::{CONTROL, FOREGROUND, PANEL, Rect, Theme, buffered, invalidate, permanent_brush, start_gdi_plus};
use crate::view::{draw_game_row, draw_window};
use crate::win::{from_wide, wide};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TITLE: &str = "FrameTempo";
const CLASS: &str = "FrameTempoWindow";
const SIZE: (f32, f32) = (900.0, 640.0);
const MINIMUM_SIZE: (f32, f32) = (800.0, 580.0);
const LIVE_TIMER: usize = 1;
const TUNE_TIMER: usize = 2;
const LIVE_MS: u32 = 200;
const SAMPLING_MS: u32 = 15;
const WAITING_MS: u32 = 1000;
/// O item do menu, longe dos números dos jogos.
const CHOOSE_FILE: usize = 10_000;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Fora do `App` porque o Windows pede a pintura de botões no meio de uma ação dele.
    static THEME: RefCell<Rc<Theme>> = RefCell::new(Rc::new(Theme::new(1.0)));
}

/// `None` quando o `App` já está em uso: é uma notificação causada por ele mesmo, que não é ação do usuário.
fn with_app<T>(action: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(action))
}

fn theme() -> Rc<Theme> {
    THEME.with(|theme| theme.borrow().clone())
}

pub fn run() {
    // Uma segunda cópia ajustaria os mesmos jogos.
    // SAFETY: os textos terminam em zero; as janelas são só consultadas ou trazidas para a frente.
    unsafe {
        let open = FindWindowW(wide(CLASS).as_ptr(), null());
        if !open.is_null() {
            ShowWindow(open, SW_RESTORE);
            SetForegroundWindow(open);
            return;
        }
    }
    start_gdi_plus();
    use_dark_menus();
    let window = create_window();
    // SAFETY: laço de mensagens padrão; `message` vive durante ele.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            track_hover(&message);
            if IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn create_window() -> HWND {
    // SAFETY: `procedure` tem a assinatura pedida, e todos os textos terminam em zero.
    unsafe {
        let scale = GetDpiForSystem() as f32 / 96.0;
        let instance = GetModuleHandleW(null());
        let class = wide(CLASS);
        let definition = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1 as _),
            hIconSm: LoadImageW(instance, 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), 0),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&definition);
        let (width, height) = ((SIZE.0 * scale) as i32, (SIZE.1 * scale) as i32);
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let (x, y) = (work.left + (work.right - work.left - width) / 2, work.top + (work.bottom - work.top - height) / 2);
        let window = CreateWindowExW(0, class.as_ptr(), wide(TITLE).as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, x, y.max(work.top), width, height, null_mut(), null_mut(), instance, null());
        let dark = 1i32;
        DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const dark).cast(), size_of::<i32>() as u32);

        let theme = Rc::new(Theme::new(scale));
        THEME.set(theme.clone());
        let refresh_rate = refresh_rate();
        let presets = presets(refresh_rate);
        let labels: Vec<(String, bool)> = presets.iter().map(|&fps| (format_fps(fps), fps == refresh_rate)).collect();
        let controls = Controls::create(window, &theme, &labels, &MODES.map(|(_, label, _)| label));
        let games = controls.games;
        let mut app = App::new(window, controls, theme, presets, refresh_rate);
        app.connect();
        app.relayout();
        APP.set(Some(app));

        // Quem abre o programa pode pedir a janela minimizada.
        ShowWindow(window, SW_SHOWDEFAULT);
        SetFocus(games);
        // O anel de foco só aparece quando o teclado entra em uso; o Windows o liga sozinho.
        let hide_focus = UIS_SET | (UISF_HIDEFOCUS | UISF_HIDEACCEL) << 16;
        send(window, WM_CHANGEUISTATE, hide_focus as WPARAM, 0);
        SetTimer(window, LIVE_TIMER, WAITING_MS, None);
        SetTimer(window, TUNE_TIMER, WAITING_MS, None);
        window
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: os ponteiros em `lparam` são os que o Windows documenta para cada mensagem, válidos durante ela.
    unsafe {
        match message {
            WM_COMMAND => command(window, wparam as u32 & 0xFFFF, (wparam as u32) >> 16),
            WM_NOTIFY => {
                let header = &*(lparam as *const NMHDR);
                if header.code == NM_CUSTOMDRAW && header.idFrom != 0 {
                    return paint_button(&*(lparam as *const NMCUSTOMDRAW));
                }
            }
            WM_DRAWITEM => {
                paint_row(&*(lparam as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => return control_background(message, wparam as HDC),
            WM_PAINT => paint_window(window),
            WM_ERASEBKGND => return 1,
            WM_LBUTTONDOWN => {
                let (x, y) = (lparam as i16, (lparam >> 16) as i16);
                with_app(|app| app.focus_field_at(f32::from(x), f32::from(y)));
            }
            WM_TIMER if wparam == LIVE_TIMER => {
                if let Some(is_live) = with_app(App::show_live_stats) {
                    SetTimer(window, LIVE_TIMER, if is_live { LIVE_MS } else { WAITING_MS }, None);
                }
            }
            WM_TIMER if wparam == TUNE_TIMER => {
                if let Some(is_sampling) = with_app(App::tune) {
                    SetTimer(window, TUNE_TIMER, if is_sampling { SAMPLING_MS } else { WAITING_MS }, None);
                }
            }
            // O ajuste automático continua com a janela minimizada; só os números param.
            WM_SIZE if wparam as u32 == SIZE_MINIMIZED => {
                KillTimer(window, LIVE_TIMER);
            }
            WM_SIZE => {
                SetTimer(window, LIVE_TIMER, LIVE_MS, None);
                with_app(App::relayout);
            }
            WM_ACTIVATE if wparam as u32 & 0xFFFF != WA_INACTIVE => {
                with_app(App::reload_from_disk);
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_GETMINMAXINFO => {
                let scale = theme().scale;
                (*(lparam as *mut MINMAXINFO)).ptMinTrackSize = windows_sys::Win32::Foundation::POINT { x: (MINIMUM_SIZE.0 * scale) as i32, y: (MINIMUM_SIZE.1 * scale) as i32 };
            }
            WM_DPICHANGED => {
                let theme = Rc::new(Theme::new((wparam & 0xFFFF) as f32 / 96.0));
                THEME.set(theme.clone());
                with_app(|app| app.change_theme(theme));
                let area = &*(lparam as *const RECT);
                SetWindowPos(window, null_mut(), area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOZORDER | SWP_NOACTIVATE);
                with_app(App::relayout);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        0
    }
}

fn command(window: HWND, id: u32, code: u32) {
    match (id, code) {
        (FILTER, EN_CHANGE) => {
            with_app(App::fill_list);
            // SAFETY: só consulta um controle desta janela.
            invalidate(unsafe { GetDlgItem(window, FILTER as i32) }, None);
        }
        (FPS, EN_KILLFOCUS) => {
            with_app(App::commit_fps);
            invalidate(window, None);
        }
        (FILTER | FPS, EN_SETFOCUS | EN_KILLFOCUS) => invalidate(window, None),
        (GAMES, LBN_SELCHANGE) => {
            with_app(|app| app.select_row(send(app.list(), LB_GETCURSEL, 0, 0) as usize));
        }
        (id, BN_CLICKED) => click(window, id),
        _ => {}
    }
}

fn click(window: HWND, id: u32) {
    match id {
        ENTER => press_enter(),
        ADD => {
            let running = with_app(|app| app.running_candidates()).unwrap_or_default();
            if let Some(name) = ask_for_game(window, &running) {
                with_app(|app| app.add_game(&name));
            }
        }
        REMOVE => {
            with_app(App::remove_selected);
        }
        TOGGLE => {
            // SAFETY: só consulta um controle desta janela.
            let is_checked = send(unsafe { GetDlgItem(window, TOGGLE as i32) }, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
            with_app(|app| app.toggle_limit(is_checked));
        }
        NOTICE_ACTION => {
            with_app(App::act_on_notice);
        }
        FIRST_MODE.. => {
            with_app(|app| app.choose_mode((id - FIRST_MODE) as usize));
        }
        FIRST_PRESET.. => {
            with_app(|app| app.choose_preset((id - FIRST_PRESET) as usize));
        }
        _ => {}
    }
}

/// O que o Windows manda quando se aperta Enter fora de um botão padrão.
const ENTER: u32 = IDOK as u32;

fn press_enter() {
    // SAFETY: só consulta o controle com foco nesta thread.
    let focused = unsafe { GetFocus() };
    match unsafe { GetDlgCtrlID(focused) } as u32 {
        FPS => {
            with_app(App::commit_fps);
        }
        FILTER | GAMES | 0 => {}
        _ => {
            send(focused, BM_CLICK, 0, 0);
        }
    }
}

/// A lista do Windows não avisa por qual linha o mouse passa.
fn track_hover(message: &MSG) {
    if !matches!(message.message, WM_MOUSEMOVE | WM_MOUSELEAVE) {
        return;
    }
    with_app(|app| {
        let list = app.list();
        if message.hwnd != list || message.message == WM_MOUSELEAVE {
            return app.hover_row(None);
        }
        let found = send(list, LB_ITEMFROMPOINT, 0, message.lParam) as u32;
        let is_outside = found >> 16 != 0;
        app.hover_row((!is_outside).then_some((found & 0xFFFF) as usize));
        let mut request = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: list, dwHoverTime: 0 };
        // SAFETY: a estrutura vive até o fim da chamada.
        unsafe { TrackMouseEvent(&mut request) };
    });
}

// ---------- pintura ----------

fn paint_window(window: HWND) {
    // SAFETY: BeginPaint e EndPaint em par, com a mesma estrutura.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        with_app(|app| buffered(dc, paint.rcPaint, &theme(), |p| draw_window(p, app)));
        EndPaint(window, &paint);
    }
}

fn paint_row(item: &DRAWITEMSTRUCT) {
    if item.itemID == u32::MAX {
        return;
    }
    let theme = theme();
    let area = to_dips(&item.rcItem, theme.scale);
    let is_selected = item.itemState & ODS_SELECTED != 0;
    let has_focus = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
    let painted = with_app(|app| {
        buffered(item.hDC, item.rcItem, &theme, |p| draw_game_row(p, area, app, item.itemID as usize, is_selected, has_focus));
    });
    if painted.is_none() {
        invalidate(item.hwndItem, None);
    }
}

fn paint_button(draw: &NMCUSTOMDRAW) -> LRESULT {
    if draw.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let button = draw.hdr.hwndFrom;
    let has = |flag: u32| draw.uItemState & flag != 0;
    const HIDES_FOCUS: isize = UISF_HIDEFOCUS as isize;
    let state = ButtonState {
        is_hot: has(CDIS_HOT),
        is_pressed: has(CDIS_SELECTED),
        is_enabled: !has(CDIS_DISABLED),
        is_marked: is_marked(button),
        shows_focus: has(CDIS_FOCUS) && send(button, WM_QUERYUISTATE, 0, 0) & HIDES_FOCUS == 0,
    };
    let theme = theme();
    let area = to_dips(&draw.rc, theme.scale);
    buffered(draw.hdc, draw.rc, &theme, |p| draw_button(p, area, &text_of(button), look_of(draw.hdr.idFrom as u32), state));
    CDRF_SKIPDEFAULT as LRESULT
}

fn control_background(message: u32, dc: HDC) -> LRESULT {
    thread_local! {
        static BRUSHES: (HBRUSH, HBRUSH) = (permanent_brush(CONTROL), permanent_brush(PANEL));
    }
    // SAFETY: `dc` é o do controle, válido durante a mensagem.
    unsafe {
        SetTextColor(dc, FOREGROUND.gdi());
        SetBkColor(dc, CONTROL.gdi());
    }
    BRUSHES.with(|&(edit, list)| if message == WM_CTLCOLORLISTBOX { list } else { edit }) as LRESULT
}

fn to_dips(area: &RECT, scale: f32) -> Rect {
    let dip = |v: i32| v as f32 / scale;
    Rect::new(dip(area.left), dip(area.top), dip(area.right - area.left), dip(area.bottom - area.top))
}

// ---------- escolhas do usuário ----------

fn ask_for_file(window: HWND) -> Option<String> {
    let mut path = [0u16; 1024];
    let (title, filter) = (wide("Choose the game executable"), wide("Games (*.exe)\0*.exe\0"));
    // SAFETY: todos os textos vivem até o fim da chamada, e `nMaxFile` é o tamanho de `path`.
    let has_chosen = unsafe {
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: window,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: path.as_mut_ptr(),
            nMaxFile: path.len() as u32,
            lpstrTitle: title.as_ptr(),
            Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
            ..std::mem::zeroed()
        };
        GetOpenFileNameW(&mut dialog) != 0
    };
    has_chosen.then(|| from_wide(&path).rsplit('\\').next().unwrap_or_default().to_owned())
}

/// Oferece os jogos já abertos e, para os outros, a escolha do executável.
fn ask_for_game(window: HWND, running: &[String]) -> Option<String> {
    // SAFETY: o menu é destruído no fim, e os textos são copiados por ele.
    unsafe {
        let menu = CreatePopupMenu();
        for (i, name) in running.iter().enumerate() {
            // Num menu, um & sozinho sublinharia a letra seguinte.
            AppendMenuW(menu, MF_STRING, i + 1, wide(&name.replace('&', "&&")).as_ptr());
        }
        if running.is_empty() {
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide("Games you start appear here").as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, CHOOSE_FILE, wide("Choose a file\u{2026}").as_ptr());
        let mut button = RECT::default();
        GetWindowRect(GetDlgItem(window, ADD as i32), &mut button);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_NONOTIFY, button.left, button.top - 4, 0, window, null());
        DestroyMenu(menu);
        if chosen as usize == CHOOSE_FILE {
            return ask_for_file(window);
        }
        running.get((chosen as usize).checked_sub(1)?).cloned()
    }
}

/// Menus escuros não têm API documentada; o próprio Explorer usa esta função do uxtheme, exportada só por número.
/// Se um Windows futuro a remover, o menu fica claro.
fn use_dark_menus() {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FORCE_DARK: i32 = 2;
    // SAFETY: o ordinal existe com esta assinatura desde o Windows 10 1903.
    unsafe {
        let library = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if let Some(function) = GetProcAddress(library, SET_PREFERRED_APP_MODE as *const u8) {
            let function: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(function);
            function(FORCE_DARK);
        }
    }
}

fn refresh_rate() -> f64 {
    // SAFETY: a estrutura leva o próprio tamanho, como a API pede.
    unsafe {
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..std::mem::zeroed() };
        let is_known = EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0 && mode.dmDisplayFrequency > 1;
        if is_known { f64::from(mode.dmDisplayFrequency) } else { 60.0 }
    }
}

fn presets(refresh_rate: f64) -> Vec<f64> {
    let mut presets = vec![30.0, 60.0, 120.0, refresh_rate];
    presets.sort_by(f64::total_cmp);
    presets.dedup();
    presets
}
