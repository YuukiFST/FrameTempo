//! O ícone de cada jogo, tirado do próprio executável. O perfil do RTSS só guarda o nome do arquivo, então o caminho vem
//! do jogo aberto, da escolha do usuário ou da lista de programas que o Windows já executou.

use crate::paint::{Color, GameIcon, NEUTRAL_TINT};
use crate::win::{from_wide, wide};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, ReleaseDC};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumValueW, RegOpenKeyExW};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, IMAGE_ICON, LR_SHARED, LoadImageW, PrivateExtractIconsW};

const RUN_PROGRAMS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache";
const NAME_SUFFIX: &str = ".FriendlyAppName";
/// O lançador de um jogo da Unreal fica três pastas acima e costuma ter o ícone que falta ao executável de verdade.
const UNREAL_FOLDER: &str = r"\Binaries\Win64\";

pub struct Icons {
    size: i32,
    paths: HashMap<String, Vec<PathBuf>>,
    icons: HashMap<String, Option<GameIcon>>,
}

impl Icons {
    pub fn new(size: i32) -> Self {
        Self { size, paths: run_programs(), icons: HashMap::new() }
    }

    pub fn change_size(&mut self, size: i32) {
        self.size = size;
        self.release();
    }

    /// Um caminho visto agora vale mais que os lembrados pelo Windows.
    pub fn learn(&mut self, path: &str) {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return;
        }
        let key = key_of(&path);
        let known = self.paths.entry(key.clone()).or_default();
        if known.first() == Some(&path) {
            return;
        }
        known.insert(0, path);
        if let Some(Some(icon)) = self.icons.remove(&key) {
            // SAFETY: o ícone é nosso, e ninguém o desenha fora desta thread.
            unsafe { DestroyIcon(icon.handle) };
        }
    }

    pub fn load(&mut self, game: &str) {
        let key = game.to_lowercase();
        if !self.icons.contains_key(&key) {
            let icon = self.paths.get(&key).into_iter().flatten().find_map(|path| extract(path, self.size)).map(|handle| GameIcon { handle, tint: tint_of(handle, self.size) });
            self.icons.insert(key, icon);
        }
    }

    pub fn find(&self, game: &str) -> Option<GameIcon> {
        self.icons.get(&game.to_lowercase()).copied().flatten()
    }

    fn release(&mut self) {
        for icon in self.icons.drain().filter_map(|(_, icon)| icon) {
            // SAFETY: cada ícone veio de `PrivateExtractIconsW` e sai do mapa aqui.
            unsafe { DestroyIcon(icon.handle) };
        }
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        self.release();
    }
}

/// O logo do próprio programa. `LR_SHARED` o deixa por conta do Windows, que reaproveita cada tamanho.
pub fn load_logo(size: i32) -> HICON {
    // SAFETY: o ícone 1 é o do próprio executável.
    unsafe { LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, size, size, LR_SHARED) }
}

/// A média das cores do ícone, em que os pixels mais vivos pesam mais: o cinza de uma moldura não apaga a cor do jogo.
fn tint_of(icon: HICON, size: i32) -> Color {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    // SAFETY: os dois bitmaps que `GetIconInfo` cria são liberados aqui, e `pixels` tem o tamanho que o cabeçalho pede.
    unsafe {
        let mut parts: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut parts) == 0 {
            return NEUTRAL_TINT;
        }
        let mut format: BITMAPINFO = std::mem::zeroed();
        format.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: size, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..format.bmiHeader };
        let dc = GetDC(null_mut());
        GetDIBits(dc, parts.hbmColor, 0, size as u32, pixels.as_mut_ptr().cast(), &mut format, DIB_RGB_COLORS);
        ReleaseDC(null_mut(), dc);
        DeleteObject(parts.hbmColor);
        DeleteObject(parts.hbmMask);
    }
    let (mut sum, mut total) = ([0.0; 3], 0.0);
    for pixel in pixels.as_chunks::<4>().0 {
        let [blue, green, red, alpha] = pixel.map(f64::from);
        let (brightest, darkest) = (red.max(green).max(blue), red.min(green).min(blue));
        let weight = alpha * ((brightest - darkest) / 255.0).powi(2);
        for (sum, channel) in sum.iter_mut().zip([red, green, blue]) {
            *sum += channel * weight;
        }
        total += weight;
    }
    // Um ícone em preto e branco não tem cor a emprestar.
    if total < f64::from(size * size) {
        return NEUTRAL_TINT;
    }
    let [red, green, blue] = sum.map(|channel| (channel / total) as u8);
    Color::from_rgb(red, green, blue)
}

fn key_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn extract(path: &Path, size: i32) -> Option<HICON> {
    launcher_of(path).and_then(|launcher| extract_from(&launcher, size)).or_else(|| extract_from(path, size))
}

fn launcher_of(path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    let project = Path::new(&text[..text.find(UNREAL_FOLDER)?]);
    let launcher = project.parent()?.join(project.file_name()?).with_extension("exe");
    launcher.is_file().then_some(launcher)
}

fn extract_from(path: &Path, size: i32) -> Option<HICON> {
    let mut name = [0u16; 260];
    let text = wide(&path.to_string_lossy());
    name.get_mut(..text.len())?.copy_from_slice(&text);
    let mut icon: HICON = null_mut();
    // SAFETY: `name` tem os 260 caracteres que a função pede, e há lugar para o único ícone pedido.
    let count = unsafe { PrivateExtractIconsW(name.as_ptr(), 0, size, size, &mut icon, null_mut(), 1, 0) };
    (count == 1 && !icon.is_null()).then_some(icon)
}

/// Os executáveis que o Windows já abriu nesta conta, pelo nome do arquivo.
fn run_programs() -> HashMap<String, Vec<PathBuf>> {
    let mut programs: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut key: HKEY = null_mut();
    // SAFETY: a chave é aberta só para leitura e fechada no fim; `length` é o tamanho de `name` a cada volta.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_PROGRAMS).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return programs;
        }
        let mut name = [0u16; 1024];
        for index in 0.. {
            let mut length = name.len() as u32;
            if RegEnumValueW(key, index, name.as_mut_ptr(), &mut length, null(), null_mut(), null_mut(), null_mut()) != 0 {
                break;
            }
            if let Some(path) = from_wide(&name).strip_suffix(NAME_SUFFIX).map(PathBuf::from) {
                programs.entry(key_of(&path)).or_default().push(path);
            }
        }
        RegCloseKey(key);
    }
    programs
}
