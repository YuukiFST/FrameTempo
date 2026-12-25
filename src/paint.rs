//! Desenho da interface: texto pelo GDI e formas suavizadas pelo GDI+, sem carregar o driver de vídeo.
//! As medidas são em DIPs (1/96 de polegada); a escala da tela entra só aqui.

use crate::win::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

#[derive(Clone, Copy, PartialEq)]
pub struct Color(u32);

pub const CANVAS: Color = Color(0x0B0C0E);
/// A barra lateral e os painéis.
pub const PANEL: Color = Color(0x131417);
pub const CONTROL: Color = Color(0x1C1E22);
pub const HOVER: Color = Color(0x26292E);
pub const BORDER: Color = Color(0x30343A);
/// A chave desligada, que precisa se destacar do painel.
pub const TRACK: Color = Color(0x666B74);
pub const FOREGROUND: Color = Color(0xECEDEE);
pub const MUTED: Color = Color(0x9A9FA8);
pub const DISABLED: Color = Color(0x5C6068);
pub const ACCENT: Color = Color(0x4CC38A);
pub const ACCENT_HOVER: Color = Color(0x6BD3A0);
pub const DANGER: Color = Color(0xFF8080);

impl Color {
    pub fn gdi(self) -> u32 {
        self.0.swap_bytes() >> 8
    }

    fn argb(self) -> u32 {
        0xFF00_0000 | self.0
    }
}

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
    Title,
    /// O limite, o valor mais importante da tela.
    Field,
    Readout,
    Icon,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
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
        Self { scale, fonts: [
                font("Segoe UI", 13.0, FW_NORMAL, CLEARTYPE_QUALITY),
                font("Segoe UI", 14.0, FW_NORMAL, CLEARTYPE_QUALITY),
                font("Segoe UI", 20.0, FW_SEMIBOLD, CLEARTYPE_QUALITY),
                font("Segoe UI", 20.0, FW_SEMIBOLD, CLEARTYPE_QUALITY),
                font("Segoe UI", 24.0, FW_NORMAL, CLEARTYPE_QUALITY),
                // Traços finos ganhariam bordas coloridas com o ClearType.
                font("Segoe MDL2 Assets", 14.0, FW_NORMAL, ANTIALIASED_QUALITY),
            ] }
    }

    pub fn font(&self, font: Font) -> HFONT {
        self.fonts[font as usize]
    }

    pub fn text_width(&self, text: &str, font: Font) -> f32 {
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
        size.cx as f32 / self.scale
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
        self.with_round_path(area, radius, |path| unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(color.argb(), &mut brush);
            GdipFillPath(self.graphics, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
        });
    }

    pub fn ring(&self, area: Rect, radius: f32, width: f32, color: Color) {
        self.with_round_path(area.inset(width / 2.0, width / 2.0), radius, |path| {
            self.with_pen(color, width, |pen| unsafe {
                GdipDrawPath(self.graphics, pen, path);
            });
        });
    }

    pub fn dot(&self, x: f32, y: f32, diameter: f32, color: Color) {
        let ((x, y), d) = (self.point(x, y), diameter * self.theme.scale);
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(color.argb(), &mut brush);
            GdipFillEllipse(self.graphics, brush.cast(), x, y, d, d);
            GdipDeleteBrush(brush.cast());
        }
    }

    pub fn dashed_line(&self, from: (f32, f32), to: (f32, f32), color: Color) {
        let ((x1, y1), (x2, y2)) = (self.point(from.0, from.1), self.point(to.0, to.1));
        self.with_pen(color, 1.0, |pen| unsafe {
            GdipSetPenDashStyle(pen, DashStyleDash);
            GdipDrawLine(self.graphics, pen, x1, y1, x2, y2);
        });
    }

    pub fn polyline(&self, points: impl Iterator<Item = (f32, f32)>, width: f32, color: Color) {
        let points: Vec<PointF> = points.map(|(x, y)| self.point(x, y)).map(|(X, Y)| PointF { X, Y }).collect();
        self.with_pen(color, width, |pen| unsafe {
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawLines(self.graphics, pen, points.as_ptr(), points.len() as i32);
        });
    }

    /// Uma linha, centrada na altura de `area` e cortada com reticências se não couber.
    pub fn text(&self, text: &str, area: Rect, font: Font, color: Color, align: Align) {
        let align = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        self.draw_text(text, self.pixels(area), font, color, align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    /// Texto com quebra de linha, centrado na altura de `area`.
    pub fn paragraph(&self, text: &str, area: Rect, font: Font, color: Color) {
        let area = self.pixels(area);
        let mut needed = area;
        let height = self.draw_text_in(text, &mut needed, font, color, DT_WORDBREAK | DT_CALCRECT);
        let top = area.top + (area.bottom - area.top - height).max(0) / 2;
        self.draw_text(text, RECT { top, ..area }, font, color, DT_WORDBREAK);
    }

    fn draw_text(&self, text: &str, mut area: RECT, font: Font, color: Color, format: u32) {
        self.draw_text_in(text, &mut area, font, color, format);
    }

    fn draw_text_in(&self, text: &str, area: &mut RECT, font: Font, color: Color, format: u32) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            // O GDI+ acumula operações, e o texto do GDI precisa sair por cima delas.
            GdipFlush(self.graphics, FlushIntentionFlush);
            let previous = SelectObject(self.dc, self.theme.font(font));
            SetTextColor(self.dc, color.gdi());
            let height = DrawTextW(self.dc, text.as_ptr(), text.len() as i32, area, format | DT_NOPREFIX);
            SelectObject(self.dc, previous);
            height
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
