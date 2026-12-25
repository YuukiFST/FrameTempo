//! Lê e grava limites pela API de perfis exportada por RTSSHooks64.dll.
//! Um jogo é o nome do executável; o perfil global é a string vazia.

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

pub const GLOBAL: &str = "";
const FRACTIONAL_DENOMINATOR: u32 = 1000;
const UPDATE_SETTINGS_MESSAGE: u32 = WM_APP + 100;
/// O `PassiveWaitLimit` que a versão 1.0 gravava.
const OUTDATED_PASSIVE_WAIT: i32 = 250;
const LATENCY_CUT_KEY: &str = "PreemptiveWaitThreshold";

/// Espera do limitador medida em .perf: dorme até 500 us antes do alvo e só então gira a CPU.
/// O padrão do RTSS gira por até 2000 us, com a mesma precisão. Sem dormir nos últimos 750 us, um corte de latência
/// não estraga o ritmo: com 250, o erro p99 ia de 2 para mais de 100 us.
const PRECISE_WAIT: [(&str, i32); 3] = [("PassiveWaitLimit", 750), ("ActiveWaitLimit", 500), ("PassiveWaitThreshold", 100)];

/// Perfis dos codificadores de vídeo do RTSS, que dividem a pasta com os jogos.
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
        // SAFETY: a DLL é a que o próprio RTSS instala, e fica carregada até o fim do processo.
        let library = unsafe { LoadLibraryW(path.as_ptr()) };
        if library.is_null() {
            return Err(Error::last_os("Could not load RTSSHooks64.dll"));
        }
        // SAFETY: as assinaturas são as do SDK do RTSS, e `export` nunca devolve um endereço nulo.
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
        Ok(LimitSettings {
            fps: f64::from(self.get(c"FramerateLimit")?) / f64::from(self.get(c"FramerateLimitDenominator")?.max(1)),
            mode: LimiterMode::from_rtss(self.get(c"SyncLimiter")?),
            latency_cut: self.read_key(game, LATENCY_CUT_KEY),
        })
    }

    pub fn write(&self, game: &str, settings: &LimitSettings) -> Result<()> {
        call(self.load, game)?;
        let denominator = if settings.fps.fract() == 0.0 { 1 } else { FRACTIONAL_DENOMINATOR };
        // O RTSS recusa um limite acima de denominador * 1000, então o denominador vai primeiro.
        self.set(c"FramerateLimitDenominator", denominator)?;
        self.set(c"FramerateLimit", (settings.fps * f64::from(denominator)).round() as u32)?;
        self.set(c"SyncLimiter", settings.mode as u32)?;
        if game != GLOBAL && self.get(c"AppDetectionLevel")? == 0 {
            self.set(c"AppDetectionLevel", 1)?;
        }
        call(self.save, game)?;

        // Chaves que a API de perfis não expõe; sem elas, o RTSS volta ao próprio padrão.
        let is_precise = settings.mode == LimiterMode::FrontEdgeSync;
        // No Reflex quem espera é o driver, então estas chaves não valem lá.
        let waits_in_rtss = settings.mode != LimiterMode::Reflex;
        for (key, value) in PRECISE_WAIT {
            self.write_key(game, key, waits_in_rtss.then_some(value))?;
        }
        self.write_key(game, LATENCY_CUT_KEY, (is_precise && settings.latency_cut > 0).then_some(settings.latency_cut))?;
        self.notify_rtss();
        Ok(())
    }

    /// Se o perfil é da versão 1.0, cujas esperas e cortes de latência pioravam o ritmo.
    pub fn is_outdated(&self, game: &str) -> bool {
        PRECISE_WAIT.iter().all(|&(key, value)| self.read_key(game, key) == if key == "PassiveWaitLimit" { OUTDATED_PASSIVE_WAIT } else { value })
    }

    pub fn write_latency_cut(&self, game: &str, cut: i32) -> Result<()> {
        self.write_key(game, LATENCY_CUT_KEY, (cut > 0).then_some(cut))?;
        self.notify_rtss();
        Ok(())
    }

    /// Devolve o conteúdo do perfil apagado, para `restore`.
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
        // SAFETY: os textos terminam em zero e vivem até o fim da chamada.
        unsafe { GetPrivateProfileIntW(section.as_ptr(), key.as_ptr(), 0, path.as_ptr()) as i32 }
    }

    fn write_key(&self, game: &str, key: &str, value: Option<i32>) -> Result<()> {
        let (section, key, path) = (wide("Framerate"), wide(key), self.wide_path(game));
        let value = value.map(|v| wide(&v.to_string()));
        // SAFETY: os textos terminam em zero e vivem até o fim da chamada; valor nulo apaga a chave.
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
        // SAFETY: a propriedade é um DWORD e o tamanho informado é o dele.
        let found = unsafe { (self.get)(property.as_ptr(), (&raw mut value).cast(), size_of::<u32>() as u32) };
        if found == 0 {
            return Err(Error(format!("RTSS does not recognize the property {}.", property.to_string_lossy())));
        }
        Ok(value)
    }

    fn set(&self, property: &CStr, wanted: u32) -> Result<()> {
        let mut value = wanted;
        // SAFETY: como em `get`.
        unsafe { (self.set)(property.as_ptr(), (&raw mut value).cast(), size_of::<u32>() as u32) };
        if self.get(property)? != wanted {
            return Err(Error(format!("RTSS rejected {} = {wanted}.", property.to_string_lossy())));
        }
        Ok(())
    }

    fn notify_rtss(&self) {
        // SAFETY: a função não recebe nada, e a mensagem não leva ponteiros.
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
    // SAFETY: `name` termina em zero, e a DLL copia o que precisa.
    unsafe { function(name.as_ptr().cast()) };
    Ok(())
}

/// Nunca devolve `Ok(None)`: quem chama converte o resultado num ponteiro de função.
fn export(library: HMODULE, name: &CStr) -> Result<FARPROC> {
    // SAFETY: o nome termina em zero.
    let address = unsafe { GetProcAddress(library, name.as_ptr().cast()) };
    if address.is_none() {
        return Err(Error(format!("RTSSHooks64.dll does not export {}.", name.to_string_lossy())));
    }
    Ok(address)
}
