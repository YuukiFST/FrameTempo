//! The FPS limiter of the NVIDIA driver, for games our code must not enter when RTSS is not installed. The driver reads it when
//! a game opens. Ids and layouts from the official SDK: https://github.com/NVIDIA/nvapi (nvapi_interface.h, nvapi.h).

use crate::win::{Error, Result, wide};
use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

const INITIALIZE: u32 = 0x0150_E828;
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

/// "Max Frame Rate" in the NVIDIA Control Panel. Whole numbers only.
const FRAME_RATE_LIMIT: u32 = 0x1083_5002;
const LARGEST_LIMIT: f64 = 1023.0;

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

pub struct Driver {
    query: Query,
}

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

impl Driver {
    /// `None` without an NVIDIA card.
    pub fn open() -> Option<Self> {
        // SAFETY: the library comes from the system folder and stays loaded until the process ends.
        let query = unsafe {
            let library = LoadLibraryExW(wide("nvapi64.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if library.is_null() {
                return None;
            }
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(GetProcAddress(library, c"nvapi_QueryInterface".as_ptr().cast())?)
        };
        let driver = Self { query };
        (call!(driver, INITIALIZE) == 0).then_some(driver)
    }

    /// Limits a program from the next time it opens; the empty name is every program without a limit of its own. A limit of 0
    /// keeps the general one away from it.
    pub fn limit(&self, executable: &str, fps: f64) -> Result<()> {
        self.edit(|session| {
            let profile = match self.profile_of(session, executable)? {
                Some(profile) => profile,
                None => self.create_profile(session, executable)?,
            };
            let mut setting: Box<Setting> = zeroed();
            (setting.version, setting.id) = (version_of::<Setting>(1), FRAME_RATE_LIMIT);
            setting.current.number = fps.round().min(LARGEST_LIMIT) as u32;
            self.check(call!(self, SET_SETTING, session => Session, profile => Profile, &mut *setting => *mut Setting))
        })
    }

    /// The program goes back to the general limit.
    pub fn forget(&self, executable: &str) -> Result<()> {
        self.edit(|session| {
            let mut ours: Profile = null_mut();
            let name = text(&profile_name(executable));
            if call!(self, FIND_PROFILE, session => Session, name.as_ptr() => *const u16, &mut ours => *mut Profile) == 0 {
                return self.check(call!(self, DELETE_PROFILE, session => Session, ours => Profile));
            }
            let Some(profile) = self.profile_of(session, executable)? else { return Ok(()) };
            match call!(self, DELETE_SETTING, session => Session, profile => Profile, FRAME_RATE_LIMIT => u32) {
                SETTING_NOT_FOUND => Ok(()),
                status => self.check(status),
            }
        })
    }

    fn edit(&self, change: impl FnOnce(Session) -> Result<()>) -> Result<()> {
        let mut session: Session = null_mut();
        self.check(call!(self, CREATE_SESSION, &mut session => *mut Session))?;
        let result = self
            .check(call!(self, LOAD_SETTINGS, session => Session))
            .and_then(|()| change(session))
            .and_then(|()| self.check(call!(self, SAVE_SETTINGS, session => Session)));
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
