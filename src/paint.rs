//! Desenho da interface: texto pelo GDI e formas suavizadas pelo GDI+, sem carregar o driver de vídeo.
//! As medidas são em DIPs (1/96 de polegada); a escala da tela entra só aqui.

use crate::win::{from_wide, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON};

#[derive(Clone, Copy, PartialEq)]
pub struct Color(u32);

pub const CANVAS: Color = Color(0x0A0B0D);
/// A faixa de um jogo.
pub const ROW: Color = Color(0x121417);
pub const CONTROL: Color = Color(0x17191D);
pub const HOVER: Color = Color(0x1F2226);
/// O fundo de um jogo sem ícone e dos botões de um aviso.
pub const TILE: Color = Color(0x282B31);
pub const EDGE: Color = Color(0x1B1D21);
pub const EDGE_SELECTED: Color = Color(0x34373D);
pub const FOREGROUND: Color = Color(0xE9EBEE);
pub const MUTED: Color = Color(0x878C94);
/// A linha do limite e o foco do teclado.
pub const LIGHT: Color = Color(0xDCEBFF);
pub const GLOW: Color = Color(0x9FC6FF);
/// A cor de uma faixa cujo jogo não tem ícone.
pub const NEUTRAL_TINT: Color = Color(0x5C708C);
pub const DANGER: Color = Color(0xFF8A7A);
/// O vermelho que o Windows usa no botão de fechar.
pub const CLOSE_HOVER: Color = Color(0xC42B1C);

/// Um ícone e a cor que mais o marca.
#[derive(Clone, Copy)]
pub struct GameIcon {
    pub handle: HICON,
    pub tint: Color,
}

impl Color {
    pub fn from_rgb(red: u8, green: u8, blue: u8) -> Self {
        Self(u32::from_be_bytes([0, red, green, blue]))
    }

    pub fn gdi(self) -> u32 {
        self.0.swap_bytes() >> 8
    }

    fn argb(self) -> u32 {
        self.alpha(1.0).0
    }

    pub fn alpha(self, opacity: f32) -> Translucent {
        Translucent(((opacity * 255.0).round() as u32) << 24 | self.0)
    }
}

#[derive(Clone, Copy)]
pub struct Translucent(u32);

#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inset(&self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, self.w - 2.0 * x, self.h - 2.0 * y)
    }

    pub fn to_pixels(self, scale: f32) -> RECT {
        let px = |v: f32| (v * scale).round() as i32;
        RECT { left: px(self.x), top: px(self.y), right: px(self.right()), bottom: px(self.bottom()) }
    }
}

#[derive(Clone, Copy)]
pub enum Font {
    Small,
    Body,
    BodyStrong,
    /// O limite de um jogo.
    Number,
    Icon,
    FrameIcon,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
}

/// O que muda com a escala da tela.
pub struct Theme {
    pub scale: f32,
    fonts: [HFONT; 6],
}

impl Theme {
    pub fn new(scale: f32) -> Self {
        let font = |name: &str, size: f32, weight: u32, quality: FONT_QUALITY| {
            // SAFETY: o nome da fonte termina em zero; a fonte é liberada no Drop.
            unsafe {
                CreateFontW(-(size * scale).round() as i32, 0, 0, 0, weight as i32, 0, 0, 0, u32::from(DEFAULT_CHARSET), u32::from(OUT_DEFAULT_PRECIS),
                    u32::from(CLIP_DEFAULT_PRECIS), u32::from(quality), u32::from(DEFAULT_PITCH), wide(name).as_ptr())
            }
        };
        // Só o Windows 11 tem as versões desenhadas para cada tamanho.
        let [text, display] = ["Segoe UI Variable Text", "Segoe UI Variable Display"].map(|name| if is_installed(name) { name } else { "Segoe UI" });
        Self { scale, fonts: [
                font(text, 12.0, FW_NORMAL, CLEARTYPE_QUALITY),
                font(text, 13.0, FW_NORMAL, CLEARTYPE_QUALITY),
                font(text, 13.0, FW_SEMIBOLD, CLEARTYPE_QUALITY),
                font(display, 17.0, FW_SEMIBOLD, CLEARTYPE_QUALITY),
                // Traços finos ganhariam bordas coloridas com o ClearType.
                font("Segoe MDL2 Assets", 16.0, FW_NORMAL, ANTIALIASED_QUALITY),
                font("Segoe MDL2 Assets", 10.0, FW_NORMAL, ANTIALIASED_QUALITY),
            ] }
    }

    pub fn pixels(&self, dips: f32) -> i32 {
        (dips * self.scale).round() as i32
    }

    pub fn font(&self, font: Font) -> HFONT {
        self.fonts[font as usize]
    }

    pub fn text_width(&self, text: &str, font: Font) -> f32 {
        self.text_size(text, font).0
    }

    pub fn line_height(&self, font: Font) -> f32 {
        self.text_size("0", font).1
    }

    pub fn paragraph_height(&self, text: &str, width: f32, font: Font) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut area = RECT { right: self.pixels(width), ..RECT::default() };
        // SAFETY: o contexto da tela é devolvido no fim, com a fonte original de volta.
        unsafe {
            let dc = GetDC(null_mut());
            let previous = SelectObject(dc, self.font(font));
            DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut area, DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX);
            SelectObject(dc, previous);
            ReleaseDC(null_mut(), dc);
        }
        (area.bottom as f32 / self.scale).ceil()
    }

    fn text_size(&self, text: &str, font: Font) -> (f32, f32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        // SAFETY: o contexto da tela é devolvido no fim, com a fonte original de volta.
        unsafe {
            let dc = GetDC(null_mut());
            let previous = SelectObject(dc, self.font(font));
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
            SelectObject(dc, previous);
            ReleaseDC(null_mut(), dc);
        }
        (size.cx as f32 / self.scale, size.cy as f32 / self.scale)
    }
}

impl Drop for Theme {
    fn drop(&mut self) {
        for font in self.fonts {
            // SAFETY: as fontes são deste tema, e nenhum contexto fica com elas selecionadas.
            unsafe { DeleteObject(font) };
        }
    }
}

/// O GDI troca em silêncio uma fonte que falta por outra qualquer.
fn is_installed(font: &str) -> bool {
    // SAFETY: a fonte de teste é liberada depois de sair do contexto, que é devolvido no fim.
    unsafe {
        let dc = GetDC(null_mut());
        let probe = CreateFontW(0, 0, 0, 0, 0, 0, 0, 0, u32::from(DEFAULT_CHARSET), 0, 0, 0, 0, wide(font).as_ptr());
        let previous = SelectObject(dc, probe);
        let mut found = [0u16; LF_FACESIZE as usize];
        GetTextFaceW(dc, found.len() as i32, found.as_mut_ptr());
        SelectObject(dc, previous);
        DeleteObject(probe);
        ReleaseDC(null_mut(), dc);
        from_wide(&found).eq_ignore_ascii_case(font)
    }
}

pub fn start_gdi_plus() {
    let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
    let mut token = 0;
    // SAFETY: a biblioteca fica ativa até o fim do processo.
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}

pub struct Painter<'a> {
    pub theme: &'a Theme,
    dc: HDC,
    graphics: *mut GpGraphics,
    /// Canto da região pintada, em pixels.
    origin: (i32, i32),
}

/// Desenha `area` (em pixels de `dc`) numa imagem e a copia de uma vez, para não piscar.
pub fn buffered(dc: HDC, area: RECT, theme: &Theme, draw: impl FnOnce(&Painter)) {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 {
        return;
    }
    // SAFETY: tudo que é criado aqui é liberado aqui, na ordem inversa, com o bitmap original selecionado de volta.
    unsafe {
        let memory = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, width, height);
        let previous = SelectObject(memory, bitmap);
        SetBkMode(memory, TRANSPARENT as i32);
        let mut graphics = null_mut();
        GdipCreateFromHDC(memory, &mut graphics);
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
        draw(&Painter { theme, dc: memory, graphics, origin: (area.left, area.top) });
        GdipDeleteGraphics(graphics);
        BitBlt(dc, area.left, area.top, width, height, memory, 0, 0, SRCCOPY);
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
    }
}

// SAFETY (todos os blocos abaixo): `dc` e `graphics` vivem durante a chamada de `draw`, e cada pincel, caneta e
// caminho é liberado no mesmo bloco que o cria.
impl Painter<'_> {
    pub fn fill(&self, area: Rect, color: Color) {
        let area = self.pixels(area);
        unsafe {
            GdipFlush(self.graphics, FlushIntentionFlush);
            let brush = CreateSolidBrush(color.gdi());
            FillRect(self.dc, &area, brush);
            DeleteObject(brush);
        }
    }

    pub fn round(&self, area: Rect, radius: f32, color: Color) {
        self.with_round_path(area, radius, |path| self.fill_path(path, color.argb()));
    }

    pub fn ring(&self, area: Rect, radius: f32, width: f32, color: Color) {
        self.with_round_path(area.inset(width / 2.0, width / 2.0), radius, |path| {
            self.with_pen(color, width, |pen| unsafe {
                GdipDrawPath(self.graphics, pen, path);
            });
        });
    }

    /// Preenche `area` com cores que mudam da esquerda para a direita. As posições vão de 0 a 1, em ordem.
    pub fn gradient(&self, area: Rect, radius: f32, stops: &[(f32, Translucent)]) {
        let ((x, y), scale) = (self.point(area.x, area.y), self.theme.scale);
        // Sem a folga de um pixel, o pincel recomeça na borda e deixa um risco da cor do outro lado.
        let span = RectF { X: x - 1.0, Y: y, Width: area.w * scale + 2.0, Height: area.h * scale };
        let (positions, colors): (Vec<f32>, Vec<u32>) = stops.iter().map(|(position, color)| (*position, color.0)).unzip();
        self.with_round_path(area, radius, |path| unsafe {
            let mut brush = null_mut();
            GdipCreateLineBrushFromRect(&span, colors[0], colors[0], LinearGradientModeHorizontal, WrapModeTile, &mut brush);
            GdipSetLinePresetBlend(brush, colors.as_ptr(), positions.as_ptr(), colors.len() as i32);
            GdipFillPath(self.graphics, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
        });
    }

    pub fn fill_soft(&self, area: Rect, color: Translucent) {
        let ((x, y), scale) = (self.point(area.x, area.y), self.theme.scale);
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(color.0, &mut brush);
            GdipFillRectangle(self.graphics, brush.cast(), x, y, area.w * scale, area.h * scale);
            GdipDeleteBrush(brush.cast());
        }
    }

    pub fn icon(&self, icon: HICON, area: Rect) {
        let area = self.pixels(area);
        unsafe {
            GdipFlush(self.graphics, FlushIntentionFlush);
            DrawIconEx(self.dc, area.left, area.top, icon, area.right - area.left, area.bottom - area.top, 0, null_mut(), DI_NORMAL);
        }
    }

    fn fill_path(&self, path: *mut GpPath, argb: u32) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillPath(self.graphics, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
        }
    }

    /// Uma linha, centrada na altura de `area` e cortada com reticências se não couber.
    pub fn text(&self, text: &str, area: Rect, font: Font, color: Color, align: Align) {
        let align = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
        };
        self.draw_text(text, self.pixels(area), font, color, align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    /// Texto com quebra de linha.
    pub fn paragraph(&self, text: &str, area: Rect, font: Font, color: Color) {
        self.draw_text(text, self.pixels(area), font, color, DT_WORDBREAK);
    }

    fn draw_text(&self, text: &str, mut area: RECT, font: Font, color: Color, format: u32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            // O GDI+ acumula operações, e o texto do GDI precisa sair por cima delas.
            GdipFlush(self.graphics, FlushIntentionFlush);
            let previous = SelectObject(self.dc, self.theme.font(font));
            SetTextColor(self.dc, color.gdi());
            DrawTextW(self.dc, text.as_ptr(), text.len() as i32, &mut area, format | DT_NOPREFIX);
            SelectObject(self.dc, previous);
        }
    }

    fn with_round_path(&self, area: Rect, radius: f32, draw: impl FnOnce(*mut GpPath)) {
        let ((x, y), scale) = (self.point(area.x, area.y), self.theme.scale);
        let (w, h) = (area.w * scale, area.h * scale);
        let d = (2.0 * radius * scale).min(w).min(h);
        if d <= 0.0 {
            return;
        }
        unsafe {
            let mut path = null_mut();
            GdipCreatePath(FillModeAlternate, &mut path);
            for (left, top, start) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
                GdipAddPathArc(path, left, top, d, d, start, 90.0);
            }
            GdipClosePathFigure(path);
            draw(path);
            GdipDeletePath(path);
        }
    }

    fn with_pen(&self, color: Color, width: f32, draw: impl FnOnce(*mut GpPen)) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(color.argb(), width * self.theme.scale, UnitPixel, &mut pen);
            draw(pen);
            GdipDeletePen(pen);
        }
    }

    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.theme.scale - self.origin.0 as f32, y * self.theme.scale - self.origin.1 as f32)
    }

    fn pixels(&self, area: Rect) -> RECT {
        let area = area.to_pixels(self.theme.scale);
        let (x, y) = self.origin;
        RECT { left: area.left - x, top: area.top - y, right: area.right - x, bottom: area.bottom - y }
    }
}

/// Pincel que vive até o fim do processo, para o fundo dos controles do Windows.
pub fn permanent_brush(color: Color) -> HBRUSH {
    // SAFETY: não recebe ponteiros.
    unsafe { CreateSolidBrush(color.gdi()) }
}

pub fn invalidate(window: windows_sys::Win32::Foundation::HWND, area: Option<RECT>) {
    // SAFETY: a área vive até o fim da chamada; nula pede a janela inteira.
    unsafe { InvalidateRect(window, area.as_ref().map_or(null(), |a| a), 0) };
}
