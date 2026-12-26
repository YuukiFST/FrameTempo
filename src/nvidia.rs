//! The FPS limiter of the NVIDIA driver, for games our code must not enter when RTSS is not installed. The driver reads it when
//! a game opens. Ids and layouts from the official SDK: https://github.com/NVIDIA/nvapi (nvapi_interface.h, nvapi.h).

use crate::win::{Error, Result, wide};
use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

const INITIALIZE: u32 = 0x0150_E828;
const UNLOAD: u32 = 0xD22B_DD7E;
const ERROR_MESSAGE: u32 = 0x6C2D_048C;
const CREATE_SESSION: u32 = 0x0694_D52E;
const DESTROY_SESSION: u32 = 0xDAD9_CFF8;
const LOAD_SETTINGS: u32 = 0x375D_BD6B;
const SAVE_SETTINGS: u32 = 0xFCBC_7E14;
const BASE_PROFILE: u32 = 0xDA84_66A0;
const FIND_APPLICATION: u32 = 0xEEE5_66B2;
const FIND_PROFILE: u32 = 0x7E4A_9A0B;
const CREATE_PROFILE: u32 = 0xCC17_6068;
const DELETE_PROFILE: u32 = 0x1709_3206;
const CREATE_APPLICATION: u32 = 0x4347_A9DE;
const SET_SETTING: u32 = 0x577D_D202;
const DELETE_SETTING: u32 = 0xE4A2_6362;
/// Forms of SET_SETTING and its opposite that also know the settings missing from the SDK, as nvidiaProfileInspector uses them:
/// https://github.com/Orbmu2k/nvidiaProfileInspector (NvapiDrsWrapper.cs).
const SET_ANY_SETTING: u32 = 0x8A2C_F5F5;
const GET_ANY_SETTING: u32 = 0xEA99_498D;

/// "Max Frame Rate" in the NVIDIA Control Panel. Whole numbers only.
const FRAME_RATE_LIMIT: u32 = 0x1083_5002;
const LARGEST_LIMIT: f64 = 1023.0;
/// "Low Latency Mode: Ultra" in the NVIDIA Control Panel: at most one frame waits for the card, each one starts just in time for it,
/// and the last setting makes the panel show the choice. The ids of the last two come from nvidiaProfileInspector.
const SHORT_QUEUE: [(u32, u32); 3] = [(0x007B_A09E, 1), (0x1083_5000, 1), (0x0005_F543, 2)];

const EXECUTABLE_NOT_FOUND: i32 = -166;
const SETTING_NOT_FOUND: i32 = -160;

const TEXT: usize = 2048;
type Text = [u16; TEXT];
type Session = *mut c_void;
type Profile = *mut c_void;

#[repr(C)]
struct Setting {
    version: u32,
    name: Text,
    id: u32,
    kind: u32,
    location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined: Value,
    current: Value,
}

/// A union in the SDK; a number uses the first field.
#[repr(C)]
struct Value {
    number: u32,
    rest: [u32; 1024],
}

#[repr(C)]
struct Application {
    version: u32,
    is_predefined: u32,
    name: Text,
    friendly_name: Text,
    launcher: Text,
    file_in_folder: Text,
    flags: u32,
    command_line: Text,
}

#[repr(C)]
struct ProfileInfo {
    version: u32,
    name: Text,
    gpu_support: u32,
    is_predefined: u32,
    application_count: u32,
    setting_count: u32,
}

const fn version_of<T>(version: u32) -> u32 {
    size_of::<T>() as u32 | version << 16
}

type Query = unsafe extern "C" fn(u32) -> *const c_void;

/// Calls a function of the driver, which returns 0 when all goes well.
macro_rules! call {
    ($driver:expr, $id:expr $(, $argument:expr => $kind:ty)*) => {
        // SAFETY: each call uses the signature of its id in the SDK, and what the pointers lead to outlives the call.
        unsafe {
            let address = ($driver.query)($id);
            if address.is_null() { MISSING } else { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($kind),*) -> i32>(address)($($argument),*) }
        }
    };
}
/// NVAPI_NO_IMPLEMENTATION.
const MISSING: i32 = -3;

pub struct Driver {
    query: Query,
    library: HMODULE,
}

/// Loaded, the library takes about 5 MB.
impl Drop for Driver {
    fn drop(&mut self) {
        call!(self, UNLOAD);
        // SAFETY: loaded by `open`, and nothing of it is used after this.
        unsafe { FreeLibrary(self.library) };
    }
}

impl Driver {
    /// `None` without an NVIDIA card.
    pub fn open() -> Option<Self> {
        // SAFETY: the library comes from the system folder and stays loaded while the value lives.
        let library = unsafe { LoadLibraryExW(wide("nvapi64.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if library.is_null() {
            return None;
        }
        // SAFETY: the function has this signature in the SDK.
        let query = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(GetProcAddress(library, c"nvapi_QueryInterface".as_ptr().cast())?)
        };
        let driver = Self { query, library };
        (call!(driver, INITIALIZE) == 0).then_some(driver)
    }

    /// Limits a program from the next time it opens; the empty name is every program without a limit of its own. A limit of 0
    /// keeps the general one away from it. With a limit of its own, its frames also stop piling up in front of the card.
    pub fn limit(&self, executable: &str, fps: f64) -> Result<()> {
        self.edit(|session| {
            let profile = match self.profile_of(session, executable)? {
                Some(profile) => profile,
                None => self.create_profile(session, executable)?,
            };
            let mut setting: Box<Setting> = zeroed();
            (setting.version, setting.id) = (version_of::<Setting>(1), FRAME_RATE_LIMIT);
            setting.current.number = fps.round().min(LARGEST_LIMIT) as u32;
            self.check(call!(self, SET_SETTING, session => Session, profile => Profile, &mut *setting => *mut Setting))?;
            // Of every program without a limit, some are not games.
            if !executable.is_empty() {
                self.set_short_queue(session, profile, fps > 0.0);
            }
            Ok(true)
        })
    }

    /// Whether frames are kept from piling up in front of the card, in programs that another limiter handles. Applies the next time
    /// each one opens.
    pub fn shorten_queues<'a>(&self, programs: impl IntoIterator<Item = (&'a str, bool)>) -> Result<()> {
        self.edit(|session| programs.into_iter().try_fold(false, |has_changed, (executable, is_short)| Ok(self.shorten_queue(session, executable, is_short)? || has_changed)))
    }

    fn shorten_queue(&self, session: Session, executable: &str, is_short: bool) -> Result<bool> {
        if !is_short && self.delete_own_profile(session, executable)? {
            return Ok(true);
        }
        let profile = match self.profile_of(session, executable)? {
            Some(profile) => profile,
            None if is_short => self.create_profile(session, executable)?,
            None => return Ok(false),
        };
        Ok(self.set_short_queue(session, profile, is_short))
    }

    /// The program goes back to the general limit.
    pub fn forget(&self, executable: &str) -> Result<()> {
        self.edit(|session| {
            if self.delete_own_profile(session, executable)? {
                return Ok(true);
            }
            let Some(profile) = self.profile_of(session, executable)? else { return Ok(false) };
            if !executable.is_empty() {
                self.set_short_queue(session, profile, false);
            }
            match call!(self, DELETE_SETTING, session => Session, profile => Profile, FRAME_RATE_LIMIT => u32) {
                SETTING_NOT_FOUND => Ok(true),
                status => self.check(status).map(|()| true),
            }
        })
    }

    fn delete_own_profile(&self, session: Session, executable: &str) -> Result<bool> {
        let mut ours: Profile = null_mut();
        let name = text(&profile_name(executable));
        let is_there = call!(self, FIND_PROFILE, session => Session, name.as_ptr() => *const u16, &mut ours => *mut Profile) == 0;
        if is_there {
            self.check(call!(self, DELETE_PROFILE, session => Session, ours => Profile))?;
        }
        Ok(is_there)
    }

    /// Returns whether anything changed. A choice of the player's stays as it is, and a driver that does not know these settings only
    /// means more latency, so nothing here is a failure.
    fn set_short_queue(&self, session: Session, profile: Profile, is_short: bool) -> bool {
        let current = SHORT_QUEUE.map(|(id, _)| self.value_in(session, profile, id));
        let is_ours = current == SHORT_QUEUE.map(|(_, value)| Some(value));
        if is_short && current == [None; SHORT_QUEUE.len()] {
            for (id, value) in SHORT_QUEUE {
                let mut setting: Box<Setting> = zeroed();
                (setting.version, setting.id) = (version_of::<Setting>(1), id);
                setting.current.number = value;
                call!(self, SET_ANY_SETTING, session => Session, profile => Profile, &mut *setting => *mut Setting, 0 => u32, 0 => u32);
            }
            return true;
        }
        if !is_short && is_ours {
            for (id, _) in SHORT_QUEUE {
                call!(self, DELETE_SETTING, session => Session, profile => Profile, id => u32);
            }
            return true;
        }
        false
    }

    /// The value the profile itself has, and not one it takes from the general one.
    fn value_in(&self, session: Session, profile: Profile, id: u32) -> Option<u32> {
        /// NVDRS_CURRENT_PROFILE_LOCATION.
        const THIS_PROFILE: u32 = 0;
        let mut setting: Box<Setting> = zeroed();
        setting.version = version_of::<Setting>(1);
        let mut unused = 0;
        let status = call!(self, GET_ANY_SETTING, session => Session, profile => Profile, id => u32, &mut *setting => *mut Setting, &mut unused => *mut u32);
        (status == 0 && setting.location == THIS_PROFILE).then_some(setting.current.number)
    }

    /// `change` returns whether there is something to save.
    fn edit(&self, change: impl FnOnce(Session) -> Result<bool>) -> Result<()> {
        let mut session: Session = null_mut();
        self.check(call!(self, CREATE_SESSION, &mut session => *mut Session))?;
        let result = self
            .check(call!(self, LOAD_SETTINGS, session => Session))
            .and_then(|()| change(session))
            .and_then(|has_changed| if has_changed { self.check(call!(self, SAVE_SETTINGS, session => Session)) } else { Ok(()) });
        call!(self, DESTROY_SESSION, session => Session);
        result
    }

    /// Most known games already have a profile, and a program can only be in one.
    fn profile_of(&self, session: Session, executable: &str) -> Result<Option<Profile>> {
        let mut profile: Profile = null_mut();
        if executable.is_empty() {
            self.check(call!(self, BASE_PROFILE, session => Session, &mut profile => *mut Profile))?;
            return Ok(Some(profile));
        }
        let mut application: Box<Application> = zeroed();
        application.version = version_of::<Application>(4);
        let name = text(executable);
        match call!(self, FIND_APPLICATION, session => Session, name.as_ptr() => *const u16, &mut profile => *mut Profile, &mut *application => *mut Application) {
            EXECUTABLE_NOT_FOUND => Ok(None),
            status => self.check(status).map(|()| Some(profile)),
        }
    }

    fn create_profile(&self, session: Session, executable: &str) -> Result<Profile> {
        let mut profile: Profile = null_mut();
        let mut info: Box<ProfileInfo> = zeroed();
        info.version = version_of::<ProfileInfo>(1);
        info.name = *text(&profile_name(executable));
        self.check(call!(self, CREATE_PROFILE, session => Session, &mut *info => *mut ProfileInfo, &mut profile => *mut Profile))?;
        let mut application: Box<Application> = zeroed();
        application.version = version_of::<Application>(4);
        application.name = *text(executable);
        self.check(call!(self, CREATE_APPLICATION, session => Session, profile => Profile, &mut *application => *mut Application))?;
        Ok(profile)
    }

    fn check(&self, status: i32) -> Result<()> {
        if status == 0 {
            return Ok(());
        }
        let mut message = [0u8; 64];
        call!(self, ERROR_MESSAGE, status => i32, message.as_mut_ptr().cast() => *mut c_char);
        let message = CStr::from_bytes_until_nul(&message).map(CStr::to_string_lossy).unwrap_or_default();
        Err(Error(format!("The NVIDIA driver refused the limit: {message} ({status}).")))
    }
}

fn profile_name(executable: &str) -> String {
    format!("FrameTempo {executable}")
}

fn text(value: &str) -> Box<Text> {
    let mut text = Box::new([0; TEXT]);
    // The last unit stays zero.
    for (unit, value) in text.iter_mut().take(TEXT - 1).zip(value.encode_utf16()) {
        *unit = value;
    }
    text
}

/// The structures are too large for the stack to be a good place.
fn zeroed<T>() -> Box<T> {
    // SAFETY: only used with structures of integers, for which all zeros is a value.
    unsafe { Box::<T>::new_zeroed().assume_init() }
}
