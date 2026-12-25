//! The main window: receives the Windows messages and hands them to `App`.

use crate::app::App;
use crate::buttons::{ButtonState, draw_button};
use crate::controls::*;
use crate::frame::{WIDTH, frame_message, remove_title_bar};
use crate::paint::{CANVAS, FOREGROUND, MUTED, Rect, Theme, buffered, invalidate, permanent_brush, start_gdi_plus};
use crate::routes::Choice;
use crate::slider::{SLIDER_DRAGGED, SLIDER_PRESSED, SLIDER_RELEASED, SLIDER_REMOVED};
use crate::view::draw_window;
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
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TITLE: &str = "FrameTempo";
const CLASS: &str = "FrameTempoWindow";
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const LIVE_TIMER: usize = 1;
const TUNE_TIMER: usize = 2;
const LIVE_MS: u32 = 200;
const SAMPLING_MS: u32 = 15;
const WAITING_MS: u32 = 1000;
/// Menu items, far from the numbers of the games and modes.
const CHOOSE_FILE: usize = 10_000;
const REMOVE: usize = 10_001;
const LIMITER: usize = 10_002;
/// The window is created with this height and soon fits the content.
const FIRST_HEIGHT: f32 = 240.0;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Outside `App` because Windows asks for buttons to be painted in the middle of one of its actions.
    static THEME: RefCell<Rc<Theme>> = RefCell::new(Rc::new(Theme::new(1.0)));
}

/// `None` when `App` is already in use: it is a notification it caused itself, not a user action.
fn with_app<T>(action: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(action))
}

fn theme() -> Rc<Theme> {
    THEME.with(|theme| theme.borrow().clone())
}

pub fn run() {
    // A second copy would tune the same games.
    // SAFETY: the texts end in zero; the windows are only queried or brought to the front.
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
    // SAFETY: standard message loop; `message` lives throughout it.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn create_window() -> HWND {
    // SAFETY: `procedure` has the required signature, and all the texts end in zero.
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
        let (width, height) = ((WIDTH * scale).round() as i32, (FIRST_HEIGHT * scale).round() as i32);
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let (x, y) = (work.left + (work.right - work.left - width) / 2, work.top + (work.bottom - work.top - height) / 2);
        let window = CreateWindowExW(0, class.as_ptr(), wide(TITLE).as_ptr(), STYLE, x, y.max(work.top), width, height, null_mut(), null_mut(), instance, null());
        let dark = 1i32;
        DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const dark).cast(), size_of::<i32>() as u32);

        remove_title_bar(window);

        let theme = Rc::new(Theme::new(scale));
        THEME.set(theme.clone());
        let refresh_rate = refresh_rate();
        let mut app = App::new(window, Controls::create(window), theme, refresh_rate);
        app.connect();
        app.relayout();
        APP.set(Some(app));

        // Whoever opens the program can ask for a minimized window.
        ShowWindow(window, SW_SHOWDEFAULT);
        with_app(|app| app.focus_selected());
        // The focus ring only appears once the keyboard is used; Windows turns it on by itself.
        let hide_focus = UIS_SET | (UISF_HIDEFOCUS | UISF_HIDEACCEL) << 16;
        send(window, WM_CHANGEUISTATE, hide_focus as WPARAM, 0);
        SetTimer(window, LIVE_TIMER, WAITING_MS, None);
        SetTimer(window, TUNE_TIMER, WAITING_MS, None);
        window
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the pointers in `lparam` are the ones Windows documents for each message, valid while it is handled.
    unsafe {
        if let Some(result) = frame_message(window, message, wparam, lparam, theme().scale) {
            return result;
        }
        match message {
            WM_COMMAND => command(window, wparam as u32 & 0xFFFF, (wparam as u32) >> 16),
            WM_NOTIFY => {
                let header = &*(lparam as *const NMHDR);
                if header.code == NM_CUSTOMDRAW && header.idFrom >= FIRST_SLIDER as usize {
                    return paint_slider(&*(lparam as *const NMCUSTOMDRAW));
                }
                if header.code == NM_CUSTOMDRAW && header.idFrom != 0 {
                    return paint_button(&*(lparam as *const NMCUSTOMDRAW));
                }
            }
            WM_CTLCOLOREDIT => return number_background(wparam as HDC, lparam as HWND),
            WM_PAINT => paint_window(window),
            WM_ERASEBKGND => return 1,
            SLIDER_PRESSED => {
                with_app(|app| app.press_row(row_of(wparam), i32::from(lparam as i16)));
            }
            SLIDER_DRAGGED => {
                with_app(|app| app.drag_row(i32::from(lparam as i16)));
            }
            SLIDER_RELEASED => {
                with_app(App::release_row);
            }
            SLIDER_REMOVED => {
                with_app(|app| app.select(row_of(wparam)));
                with_app(App::remove_selected);
            }
            WM_HSCROLL => {
                let is_done = wparam as u32 & 0xFFFF == TB_ENDTRACK;
                let row = row_of(GetDlgCtrlID(lparam as HWND) as WPARAM);
                with_app(|app| if is_done { app.release_row() } else { app.drag_row_by_keyboard(row) });
            }
            WM_MOUSEWHEEL => {
                with_app(|app| app.scroll(if (wparam >> 16) as i16 > 0 { -1 } else { 1 }));
            }
            WM_CONTEXTMENU => {
                let id = GetDlgCtrlID(wparam as HWND) as u32;
                if (FIRST_SLIDER..FIRST_NUMBER).contains(&id) {
                    with_app(|app| app.select(row_of(id as WPARAM)));
                    open_mode_menu(window);
                }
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
            // Automatic tuning goes on with the window minimized; only the numbers stop.
            WM_SIZE if wparam as u32 == SIZE_MINIMIZED => {
                KillTimer(window, LIVE_TIMER);
            }
            WM_SIZE => {
                SetTimer(window, LIVE_TIMER, LIVE_MS, None);
            }
            WM_ACTIVATE if wparam as u32 & 0xFFFF != WA_INACTIVE => {
                with_app(App::reload_from_disk);
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_DPICHANGED => {
                let scale = (wparam & 0xFFFF) as f32 / 96.0;
                let theme = Rc::new(Theme::new(scale));
                THEME.set(theme.clone());
                with_app(|app| app.change_theme(theme));
                let area = &*(lparam as *const RECT);
                SetWindowPos(window, null_mut(), area.left, area.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                with_app(App::relayout);
            }
            // Windows ends the program at shutdown without destroying the window.
            WM_ENDSESSION if wparam != 0 => {
                with_app(App::let_outside_in_everywhere);
            }
            WM_DESTROY => {
                with_app(App::let_outside_in_everywhere);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        0
    }
}

fn row_of(slider_id: WPARAM) -> usize {
    slider_id.saturating_sub(FIRST_SLIDER as usize)
}

fn command(window: HWND, id: u32, code: u32) {
    match (id, code) {
        (FIRST_NUMBER.., EN_SETFOCUS) => {
            with_app(|app| app.select((id - FIRST_NUMBER) as usize));
            // The click that gave focus will still put the caret in its place; the selection has to come after it.
            // SAFETY: the message carries no pointers.
            unsafe { PostMessageW(GetDlgItem(window, id as i32), EM_SETSEL, 0, -1) };
        }
        (FIRST_NUMBER.., EN_KILLFOCUS) => {
            with_app(|app| app.commit_number((id - FIRST_NUMBER) as usize));
        }
        (ENTER, _) => press_enter(),
        (ADD, BN_CLICKED) => {
            let running = with_app(|app| app.running_candidates()).unwrap_or_default();
            if let Some(name) = ask_for_game(window, &running) {
                with_app(|app| app.add_game(&name));
            }
        }
        (MODE, BN_CLICKED) => open_mode_menu(window),
        (NOTICE_ACTION, BN_CLICKED) => {
            with_app(App::act_on_notice);
        }
        _ => {}
    }
}

/// What Windows sends when Enter is pressed outside a default button.
const ENTER: u32 = IDOK as u32;

fn press_enter() {
    // SAFETY: only queries the focused control on this thread.
    let focused = unsafe { GetFocus() };
    match unsafe { GetDlgCtrlID(focused) } as u32 {
        // Leaving the number writes it.
        FIRST_NUMBER.. => {
            with_app(|app| app.focus_selected());
            with_app(|app| app.commit_number(app.selected_index()));
        }
        FIRST_SLIDER.. | 0 => {}
        _ => {
            send(focused, BM_CLICK, 0, 0);
        }
    }
}

// ---------- painting ----------

fn paint_window(window: HWND) {
    // SAFETY: BeginPaint and EndPaint are paired, with the same structure.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        with_app(|app| buffered(dc, paint.rcPaint, &theme(), |p| draw_window(p, app)));
        EndPaint(window, &paint);
    }
}

fn paint_button(draw: &NMCUSTOMDRAW) -> LRESULT {
    if draw.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let button = draw.hdr.hwndFrom;
    let has = |flag: u32| draw.uItemState & flag != 0;
    let state = ButtonState {
        is_hot: has(CDIS_HOT),
        is_pressed: has(CDIS_SELECTED),
        shows_focus: has(CDIS_FOCUS) && shows_focus_rings(button),
    };
    let theme = theme();
    let area = to_dips(&draw.rc, theme.scale);
    buffered(draw.hdc, draw.rc, &theme, |p| draw_button(p, area, &text_of(button), look_of(draw.hdr.idFrom as u32), state));
    CDRF_SKIPDEFAULT as LRESULT
}

fn shows_focus_rings(control: HWND) -> bool {
    send(control, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
}

fn paint_slider(draw: &NMCUSTOMDRAW) -> LRESULT {
    if draw.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let slider = draw.hdr.hwndFrom;
    let mut area = RECT::default();
    // SAFETY: the area lives until the call ends, and the focus is only queried.
    let shows_focus = unsafe {
        GetClientRect(slider, &mut area);
        GetFocus() == slider && shows_focus_rings(slider)
    };
    let theme = theme();
    let painted = with_app(|app| {
        buffered(draw.hdc, area, &theme, |p| app.draw_row(p, to_dips(&area, theme.scale), row_of(draw.hdr.idFrom), shows_focus));
    });
    if painted.is_none() {
        invalidate(slider, None);
    }
    CDRF_SKIPDEFAULT as LRESULT
}

fn number_background(dc: HDC, number: HWND) -> LRESULT {
    thread_local! {
        static BACKGROUND: HBRUSH = permanent_brush(CANVAS);
    }
    let ink = if text_of(number) == OFF { MUTED } else { FOREGROUND };
    // SAFETY: `dc` is the control's, valid while the message is handled.
    unsafe {
        SetTextColor(dc, ink.gdi());
        SetBkColor(dc, CANVAS.gdi());
    }
    BACKGROUND.with(|&brush| brush) as LRESULT
}

fn to_dips(area: &RECT, scale: f32) -> Rect {
    let dip = |v: i32| v as f32 / scale;
    Rect::new(dip(area.left), dip(area.top), dip(area.right - area.left), dip(area.bottom - area.top))
}

// ---------- user choices ----------

fn ask_for_file(window: HWND) -> Option<String> {
    let mut path = [0u16; 1024];
    let (title, filter) = (wide("Choose the game executable"), wide("Games (*.exe)\0*.exe\0"));
    // SAFETY: all the texts live until the call ends, and `nMaxFile` is the size of `path`.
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
    has_chosen.then(|| from_wide(&path))
}

/// Offers the games already open and, for the others, a file picker for the executable.
fn ask_for_game(window: HWND, running: &[String]) -> Option<String> {
    // SAFETY: the menu is destroyed at the end, and it copies the texts.
    unsafe {
        let menu = CreatePopupMenu();
        for (i, name) in running.iter().enumerate() {
            // In a menu, a single & would underline the next letter.
            AppendMenuW(menu, MF_STRING, i + 1, wide(&name.rsplit('\\').next().unwrap_or(name).replace('&', "&&")).as_ptr());
        }
        if running.is_empty() {
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide("Games you start appear here").as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, CHOOSE_FILE, wide("Choose a file\u{2026}").as_ptr());
        let mut button = RECT::default();
        GetWindowRect(GetDlgItem(window, ADD as i32), &mut button);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, button.left, button.bottom + 4, 0, window, null());
        DestroyMenu(menu);
        if chosen as usize == CHOOSE_FILE {
            return ask_for_file(window);
        }
        running.get((chosen as usize).checked_sub(1)?).cloned()
    }
}

/// The modes of the selected game and, if it has its own profile, its removal.
fn open_mode_menu(window: HWND) {
    let limiter = with_app(|app| app.is_connected().then(|| app.limiter_menu())).flatten().flatten();
    let Some(Some((current, is_removable, modes))) = with_app(|app| app.is_connected().then(|| (app.selected_mode(), !app.selected_game().is_global(), app.modes()))) else { return };
    // SAFETY: the menu is destroyed at the end, and it copies the texts.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        for (i, (_, name, description)) in modes.iter().enumerate() {
            let check = if *name == current { MF_CHECKED } else { 0 };
            AppendMenuW(menu, MF_STRING | check, i + 1, wide(&format!("{name}\t{description}")).as_ptr());
        }
        if let Some(limiter) = &limiter {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&limiter.status).as_ptr());
            if let Some(action) = &limiter.action {
                AppendMenuW(menu, MF_STRING, LIMITER, wide(action.label).as_ptr());
            }
        }
        if is_removable {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, REMOVE, wide("Remove from the list\tDel").as_ptr());
        }
        let mut button = RECT::default();
        GetWindowRect(GetDlgItem(window, MODE as i32), &mut button);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_NONOTIFY, button.right, button.bottom + 4, 0, window, null());
        DestroyMenu(menu);
        chosen as usize
    };
    match chosen {
        0 => {}
        REMOVE => {
            with_app(App::remove_selected);
        }
        LIMITER => {
            let Some(choice) = limiter.and_then(|limiter| limiter.action).map(|action| action.choice) else { return };
            if choice != Choice::Confirmed || confirms_no_anticheat(window) {
                with_app(|app| app.choose_limiter(choice));
            }
        }
        mode => {
            with_app(|app| app.choose_mode(mode - 1));
        }
    }
}

/// The one question that can cost the player an account, so it is asked and defaults to no.
fn confirms_no_anticheat(window: HWND) -> bool {
    let text = "FrameTempo's engine runs inside the game. An anticheat can ban your account for that.\n\nAre you sure this game has no anticheat and no online matches?";
    // SAFETY: the texts live until the box closes.
    unsafe { MessageBoxW(window, wide(text).as_ptr(), wide(TITLE).as_ptr(), MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING) == IDYES }
}

/// Dark menus have no documented API; Explorer itself uses this uxtheme function, exported only by number.
/// If a future Windows removes it, the menu turns light.
fn use_dark_menus() {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FORCE_DARK: i32 = 2;
    // SAFETY: the ordinal has existed with this signature since Windows 10 1903.
    unsafe {
        let library = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if let Some(function) = GetProcAddress(library, SET_PREFERRED_APP_MODE as *const u8) {
            let function: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(function);
            function(FORCE_DARK);
        }
    }
}

fn refresh_rate() -> f64 {
    // SAFETY: the structure carries its own size, as the API requires.
    unsafe {
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..std::mem::zeroed() };
        let is_known = EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0 && mode.dmDisplayFrequency > 1;
        if is_known { f64::from(mode.dmDisplayFrequency) } else { 60.0 }
    }
}
