//! Reads and writes limits through the profile API exported by RTSSHooks64.dll.
//! A game is its executable name; the global profile is the empty string.

use crate::installation::{Installation, rtss_window};
use crate::settings::{LimitSettings, LimiterMode};
use crate::win::{Error, Result, to_ansi, wide};
use std::ffi::{CStr, c_char, c_void};
use std::fs;
use std::path::PathBuf;
use std::ptr::null;
use windows_sys::Win32::Foundation::{FARPROC, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::WindowsProgramming::{GetPrivateProfileIntW, WritePrivateProfileStringW};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// The name of the settings for every game without its own.
pub const GLOBAL: &str = "";
const FRACTIONAL_DENOMINATOR: u32 = 1000;
const UPDATE_SETTINGS_MESSAGE: u32 = WM_APP + 100;
/// The `PassiveWaitLimit` version 1.0 wrote.
const OUTDATED_PASSIVE_WAIT: i32 = 250;
const LATENCY_CUT_KEY: &str = "PreemptiveWaitThreshold";

/// The limiter's wait, measured in .perf: sleeps until 500 us before the target and only then spins the CPU.
/// The RTSS default spins for up to 2000 us, with the same precision. By not sleeping in the last 750 us, a latency cut
/// does not hurt the pace: with 250, the p99 error went from 2 to over 100 us.
const PRECISE_WAIT: [(&str, i32); 3] = [("PassiveWaitLimit", 750), ("ActiveWaitLimit", 500), ("PassiveWaitThreshold", 100)];

/// Profiles of the RTSS video encoders, which share the folder with the games.
const ENCODER_SETTINGS: [&str; 5] = ["SaveMedia", "QSV", "VCE", "NVENC", "VCEAMF"];

type ProfileCall = unsafe extern "C" fn(*const c_char);
type PropertyCall = unsafe extern "C" fn(*const c_char, *mut c_void, u32) -> i32;
type UpdateCall = unsafe extern "C" fn();

pub struct Profiles {
    directory: PathBuf,
    load: ProfileCall,
    save: ProfileCall,
    delete: ProfileCall,
    get: PropertyCall,
    set: PropertyCall,
    update: UpdateCall,
}

impl Profiles {
    pub fn open(installation: &Installation) -> Result<Self> {
        let path = wide(&installation.hooks_library().to_string_lossy());
        // SAFETY: the DLL is the one RTSS itself installs, and it stays loaded until the process ends.
        let library = unsafe { LoadLibraryW(path.as_ptr()) };
        if library.is_null() {
            return Err(Error::last_os("Could not load RTSSHooks64.dll"));
        }
        // SAFETY: the signatures are those of the RTSS SDK, and `export` never returns a null address.
        unsafe {
            Ok(Self {
                directory: installation.profiles_directory(),
                load: std::mem::transmute::<FARPROC, ProfileCall>(export(library, c"LoadProfile")?),
                save: std::mem::transmute::<FARPROC, ProfileCall>(export(library, c"SaveProfile")?),
                delete: std::mem::transmute::<FARPROC, ProfileCall>(export(library, c"DeleteProfile")?),
                get: std::mem::transmute::<FARPROC, PropertyCall>(export(library, c"GetProfileProperty")?),
                set: std::mem::transmute::<FARPROC, PropertyCall>(export(library, c"SetProfileProperty")?),
                update: std::mem::transmute::<FARPROC, UpdateCall>(export(library, c"UpdateProfiles")?),
            })
        }
    }

    pub fn list_games(&self) -> Result<Vec<String>> {
        let entries = fs::read_dir(&self.directory).map_err(|e| Error(format!("Could not read the RTSS profiles: {e}")))?;
        let mut games: Vec<String> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cfg")))
            .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
            .filter(|name| !ENCODER_SETTINGS.iter().any(|encoder| encoder.eq_ignore_ascii_case(name)))
            .collect();
        games.sort_by_key(|name| name.to_lowercase());
        Ok(games)
    }

    pub fn read(&self, game: &str) -> Result<LimitSettings> {
        call(self.load, game)?;
        let mode = LimiterMode::from_rtss(self.get(c"SyncLimiter")?);
        // Reflex chosen by the user never carries the waits of Precise.
        let is_relieving_gpu = mode == LimiterMode::Reflex && PRECISE_WAIT.iter().all(|&(key, value)| self.read_key(game, key) == value);
        Ok(LimitSettings {
            fps: f64::from(self.get(c"FramerateLimit")?) / f64::from(self.get(c"FramerateLimitDenominator")?.max(1)),
            mode: if is_relieving_gpu { LimiterMode::FrontEdgeSync } else { mode },
            latency_cut: self.read_key(game, LATENCY_CUT_KEY),
            is_relieving_gpu,
        })
    }

    pub fn write(&self, game: &str, settings: &LimitSettings) -> Result<()> {
        call(self.load, game)?;
        let denominator = if settings.fps.fract() == 0.0 { 1 } else { FRACTIONAL_DENOMINATOR };
        // RTSS rejects a limit above denominator * 1000, so the denominator goes first.
        self.set(c"FramerateLimitDenominator", denominator)?;
        self.set(c"FramerateLimit", (settings.fps * f64::from(denominator)).round() as u32)?;
        self.set(c"SyncLimiter", settings.rtss_mode() as u32)?;
        if game != GLOBAL && self.get(c"AppDetectionLevel")? == 0 {
            self.set(c"AppDetectionLevel", 1)?;
        }
        call(self.save, game)?;

        // Keys the profile API does not expose; without them, RTSS goes back to its own default.
        let is_precise = settings.mode == LimiterMode::FrontEdgeSync;
        // In Reflex the driver does the waiting, so these keys have no effect there.
        let waits_in_rtss = settings.mode != LimiterMode::Reflex;
        for (key, value) in PRECISE_WAIT {
            self.write_key(game, key, waits_in_rtss.then_some(value))?;
        }
        self.write_key(game, LATENCY_CUT_KEY, (is_precise && settings.latency_cut > 0).then_some(settings.latency_cut))?;
        self.notify_rtss();
        Ok(())
    }

    /// Whether the profile is from version 1.0, whose waits and latency cuts hurt the pace.
    pub fn is_outdated(&self, game: &str) -> bool {
        PRECISE_WAIT.iter().all(|&(key, value)| self.read_key(game, key) == if key == "PassiveWaitLimit" { OUTDATED_PASSIVE_WAIT } else { value })
    }

    pub fn write_latency_cut(&self, game: &str, cut: i32) -> Result<()> {
        self.write_key(game, LATENCY_CUT_KEY, (cut > 0).then_some(cut))?;
        self.notify_rtss();
        Ok(())
    }

    pub fn write_gpu_relief(&self, game: &str, settings: &LimitSettings) -> Result<()> {
        self.write_key(game, "SyncLimiter", Some(settings.rtss_mode() as i32))?;
        self.notify_rtss();
        Ok(())
    }

    /// Whether RTSS enters the game the next time it opens. An open game does not notice the change.
    pub fn let_rtss_in(&self, game: &str, is_allowed: bool) -> Result<()> {
        self.write_in(game, "Hooking", "EnableHooking", Some(is_allowed.into()))?;
        self.notify_rtss();
        Ok(())
    }

    /// Returns the content of the deleted profile, for `restore`.
    pub fn delete(&self, game: &str) -> Result<Vec<u8>> {
        let backup = fs::read(self.path_of(game)).map_err(|e| Error(format!("Could not read the profile: {e}")))?;
        call(self.delete, game)?;
        self.notify_rtss();
        Ok(backup)
    }

    pub fn restore(&self, game: &str, backup: &[u8]) -> Result<()> {
        fs::write(self.path_of(game), backup).map_err(|e| Error(format!("Could not restore the profile: {e}")))?;
        self.notify_rtss();
        Ok(())
    }

    fn read_key(&self, game: &str, key: &str) -> i32 {
        let (section, key, path) = (wide("Framerate"), wide(key), self.wide_path(game));
        // SAFETY: the texts end in zero and live until the call ends.
        unsafe { GetPrivateProfileIntW(section.as_ptr(), key.as_ptr(), 0, path.as_ptr()) as i32 }
    }

    fn write_key(&self, game: &str, key: &str, value: Option<i32>) -> Result<()> {
        self.write_in(game, "Framerate", key, value)
    }

    fn write_in(&self, game: &str, section: &str, key: &str, value: Option<i32>) -> Result<()> {
        let (section, key, path) = (wide(section), wide(key), self.wide_path(game));
        let value = value.map(|v| wide(&v.to_string()));
        // SAFETY: the texts end in zero and live until the call ends; a null value deletes the key.
        let written = unsafe { WritePrivateProfileStringW(section.as_ptr(), key.as_ptr(), value.as_ref().map_or(null(), |v| v.as_ptr()), path.as_ptr()) };
        if written == 0 { Err(Error::last_os("Could not write the RTSS profile")) } else { Ok(()) }
    }

    fn path_of(&self, game: &str) -> PathBuf {
        self.directory.join(if game == GLOBAL { "Global".to_owned() } else { format!("{game}.cfg") })
    }

    fn wide_path(&self, game: &str) -> Vec<u16> {
        wide(&self.path_of(game).to_string_lossy())
    }

    fn get(&self, property: &CStr) -> Result<u32> {
        let mut value = 0u32;
        // SAFETY: the property is a DWORD and the size given is its own.
        let found = unsafe { (self.get)(property.as_ptr(), (&raw mut value).cast(), size_of::<u32>() as u32) };
        if found == 0 {
            return Err(Error(format!("RTSS does not recognize the property {}.", property.to_string_lossy())));
        }
        Ok(value)
    }

    fn set(&self, property: &CStr, wanted: u32) -> Result<()> {
        let mut value = wanted;
        // SAFETY: as in `get`.
        unsafe { (self.set)(property.as_ptr(), (&raw mut value).cast(), size_of::<u32>() as u32) };
        if self.get(property)? != wanted {
            return Err(Error(format!("RTSS rejected {} = {wanted}.", property.to_string_lossy())));
        }
        Ok(())
    }

    fn notify_rtss(&self) {
        // SAFETY: the function takes nothing, and the message carries no pointers.
        unsafe {
            (self.update)();
            let window = rtss_window();
            if !window.is_null() {
                PostMessageW(window, UPDATE_SETTINGS_MESSAGE, 0, 0);
            }
        }
    }
}

fn call(function: ProfileCall, game: &str) -> Result<()> {
    let name = to_ansi(game)?;
    // SAFETY: `name` ends in zero, and the DLL copies what it needs.
    unsafe { function(name.as_ptr().cast()) };
    Ok(())
}

/// Never returns `Ok(None)`: the caller turns the result into a function pointer.
fn export(library: HMODULE, name: &CStr) -> Result<FARPROC> {
    // SAFETY: the name ends in zero.
    let address = unsafe { GetProcAddress(library, name.as_ptr().cast()) };
    if address.is_none() {
        return Err(Error(format!("RTSSHooks64.dll does not export {}.", name.to_string_lossy())));
    }
    Ok(address)
}
