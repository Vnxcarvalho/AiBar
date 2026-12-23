//! Desenho com GDI+ (já vem no Windows e não ocupa a placa de vídeo). Medidas em DIP.
use std::{cell::RefCell, collections::HashMap, ptr::null_mut, result::Result::Ok, sync::OnceLock};
use windows::{core::{HSTRING, PCWSTR}, Win32::{Foundation::*, Graphics::{Gdi::*, GdiPlus::*}, System::Com::IStream, UI::{Shell::SHCreateMemStream, WindowsAndMessaging::*}}};

pub fn start() {
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0;
    unsafe { GdiplusStartup(&mut token, &input, null_mut()); }
}

/// "#RGB", "#RRGGBB" ou "#AARRGGBB" para ARGB; cinza se não entender.
pub fn color(hex: &str) -> u32 {
    let h = hex.trim_start_matches('#');
    match (h.len(), u32::from_str_radix(h, 16)) {
        (3, Ok(v)) => 0xFF00_0000 | ((v >> 8 & 15) * 17) << 16 | ((v >> 4 & 15) * 17) << 8 | (v & 15) * 17,
        (6, Ok(v)) => 0xFF00_0000 | v,
        (8, Ok(v)) => v,
        _ => 0xFF80_8080,
    }
}

/// Aplica uma transparência de 0 a 1 a uma cor opaca.
pub fn fade(argb: u32, opacity: f64) -> u32 { (argb & 0xFF_FFFF) | ((opacity * 255.0).round() as u32) << 24 }

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }

#[derive(Clone, Copy)]
pub struct Font { pub size: f64, pub bold: bool }

/// Fonte do Windows 11, no desenho próprio para cada tamanho (em DIP); sem ela, a Segoe UI.
pub fn face(size: f64, bold: bool) -> &'static str {
    static MODERN: OnceLock<bool> = OnceLock::new();
    let modern = *MODERN.get_or_init(|| unsafe {
        let mut f = null_mut();
        GdipCreateFontFamilyFromName(windows::core::w!("Segoe UI Variable Text"), null_mut(), &mut f);
        if !f.is_null() { GdipDeleteFontFamily(f); }
        !f.is_null()
    });
    // Os nomes cortados são assim mesmo: o Windows limita a 31 letras.
    match (modern, bold) {
        (false, false) => "Segoe UI",
        (false, true) => "Segoe UI Semibold",
        (true, false) => if size < 13.0 { "Segoe UI Variable Small" } else if size < 18.0 { "Segoe UI Variable Text" } else { "Segoe UI Variable Display" },
        (true, true) => if size < 13.0 { "Segoe UI Variable Small Semibol" } else if size < 18.0 { "Segoe UI Variable Text Semibold" } else { "Segoe UI Variable Display Semib" },
    }
}

pub struct Canvas { g: *mut GpGraphics, scale: f64 }

impl Canvas {
    pub fn on(dc: HDC, scale: f64) -> Self {
        let mut g = null_mut();
        unsafe { GdipCreateFromHDC(dc, &mut g); }
        let c = Self::setup(g, scale);
        // Fundo opaco: dá para usar o ClearType, mais nítido.
        unsafe { GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit); }
        c
    }

    fn setup(g: *mut GpGraphics, scale: f64) -> Self {
        unsafe {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAlias); // sem ajuste à grade, que deixa as letras mal espaçadas
        }
        Self { g, scale }
    }

    fn px(&self, v: f64) -> f32 { (v * self.scale) as f32 }
    fn snap(&self, v: f64) -> f32 { (v * self.scale).round() as f32 }

    pub fn round_rect(&self, x: f64, y: f64, w: f64, h: f64, r: f64, fill: u32, border: Option<u32>) {
        let (x0, y0, x1, y1) = (self.snap(x), self.snap(y), self.snap(x + w), self.snap(y + h));
        if x1 - x0 <= 0.0 || y1 - y0 <= 0.0 { return; }
        unsafe {
            let path = rounded(x0, y0, x1 - x0, y1 - y0, self.px(r));
            let mut b = null_mut();
            GdipCreateSolidFill(fill, &mut b);
            GdipFillPath(self.g, b.cast(), path);
            GdipDeleteBrush(b.cast());
            GdipDeletePath(path);
            if let Some(c) = border {
                let t = self.snap(1.0).max(1.0);
                let path = rounded(x0 + t / 2.0, y0 + t / 2.0, x1 - x0 - t, y1 - y0 - t, self.px(r) - t / 2.0);
                let mut p = null_mut();
                GdipCreatePen1(c, t, UnitPixel, &mut p);
                GdipDrawPath(self.g, p, path);
                GdipDeletePen(p);
                GdipDeletePath(path);
            }
        }
    }

    /// Texto centralizado na vertical dentro da caixa.
    pub fn text(&self, s: &str, x: f64, y: f64, w: f64, h: f64, font: Font, color: u32, align: Align) {
        self.typeset(s, RectF { X: self.px(x), Y: self.px(y), Width: self.px(w), Height: self.px(h) }, font, align, false, |f, r, fmt, s| unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipDrawString(self.g, PCWSTR(s.as_ptr()), s.len() as i32, f, r, fmt, b.cast());
            GdipDeleteBrush(b.cast());
        });
    }

    /// Texto que quebra linha na largura `w`. Devolve a altura; só desenha se houver cor.
    pub fn paragraph(&self, s: &str, x: f64, y: f64, w: f64, font: Font, color: Option<u32>) -> f64 {
        let size = self.measure_in(s, w, font);
        if let Some(c) = color {
            self.typeset(s, RectF { X: self.px(x), Y: self.px(y), Width: self.px(w), Height: self.px(size.1 + 2.0) }, font, Align::Left, true, |f, r, fmt, s| unsafe {
                let mut b = null_mut();
                GdipCreateSolidFill(c, &mut b);
                GdipDrawString(self.g, PCWSTR(s.as_ptr()), s.len() as i32, f, r, fmt, b.cast());
                GdipDeleteBrush(b.cast());
            });
        }
        size.1
    }

    pub fn measure(&self, s: &str, font: Font) -> f64 { self.measure_in(s, 4000.0, font).0 }

    fn measure_in(&self, s: &str, w: f64, font: Font) -> (f64, f64) {
        let mut out = RectF::default();
        self.typeset(s, RectF { X: 0.0, Y: 0.0, Width: self.px(w), Height: 10_000.0 }, font, Align::Left, true, |f, r, fmt, s| unsafe {
            GdipMeasureString(self.g, PCWSTR(s.as_ptr()), s.len() as i32, f, r, fmt, &mut out, null_mut(), null_mut());
        });
        ((out.Width as f64 / self.scale).ceil(), (out.Height as f64 / self.scale).ceil())
    }

    fn typeset(&self, s: &str, rect: RectF, font: Font, align: Align, wrap: bool, mut act: impl FnMut(*const GpFont, &RectF, *const GpStringFormat, &[u16])) {
        if s.is_empty() { return; }
        let s: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let (mut family, mut f, mut base, mut fmt) = (null_mut(), null_mut(), null_mut(), null_mut());
            GdipCreateFontFamilyFromName(&HSTRING::from(face(font.size, font.bold)), null_mut(), &mut family);
            GdipCreateFont(family, self.px(font.size), 0, UnitPixel, &mut f);
            GdipStringFormatGetGenericTypographic(&mut base);
            GdipCloneStringFormat(base, &mut fmt);
            GdipSetStringFormatFlags(fmt, 0x4000 | if wrap { 0 } else { 0x1000 }); // NoClip | NoWrap
            GdipSetStringFormatAlign(fmt, match align { Align::Left => StringAlignmentNear, Align::Center => StringAlignmentCenter, Align::Right => StringAlignmentFar });
            GdipSetStringFormatLineAlign(fmt, if wrap { StringAlignmentNear } else { StringAlignmentCenter });
            if !f.is_null() { act(f, &rect, fmt, &s); GdipDeleteFont(f); }
            GdipDeleteStringFormat(fmt);
            if !family.is_null() { GdipDeleteFontFamily(family); }
        }
    }

    pub fn image(&self, img: *mut GpBitmap, x: f64, y: f64, size: f64) {
        unsafe { GdipDrawImageRect(self.g, img.cast(), self.snap(x), self.snap(y), self.snap(size), self.snap(size)); }
    }
}

impl Drop for Canvas { fn drop(&mut self) { unsafe { GdipDeleteGraphics(self.g); } } }

unsafe fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
    let mut p = null_mut();
    GdipCreatePath(FillModeAlternate, &mut p);
    let d = (r * 2.0).min(w).min(h).max(0.01);
    GdipAddPathArc(p, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(p, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(p, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(p);
    p
}

/// Imagem em memória, com transparência, para uma janela sem moldura.
pub struct Layer { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, gp: *mut GpBitmap, pub canvas: Option<Canvas>, w: i32, h: i32 }

impl Layer {
    pub fn new(w: i32, h: i32, scale: f64) -> Option<Self> {
        unsafe {
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default()
            }, ..Default::default() };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bmp.into());
            let (mut gp, mut g) = (null_mut(), null_mut());
            GdipCreateBitmapFromScan0(w, h, w * 4, 0x000E_200B, Some(bits as *const u8), &mut gp); // 32 bits, alfa pré-multiplicado
            GdipGetImageGraphicsContext(gp.cast(), &mut g);
            Some(Self { dc, bmp, old, gp, canvas: Some(Canvas::setup(g, scale)), w, h })
        }
    }

    /// Mostra o desenho na janela, na posição dada.
    pub fn present(mut self, hwnd: HWND, x: i32, y: i32) {
        self.canvas = None; // termina o desenho antes de copiar
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        unsafe {
            let _ = UpdateLayeredWindow(hwnd, None, Some(&POINT { x, y }), Some(&SIZE { cx: self.w, cy: self.h }), Some(self.dc),
                Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.canvas = None;
        unsafe {
            GdipDisposeImage(self.gp.cast());
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// ---------- logos ----------

pub const LOGOS: [(&str, &[u8]); 2] = [
    ("Claude", include_bytes!("../Assets/claude.png")),
    ("Antigravity", include_bytes!("../Assets/antigravity.png")),
];

/// O ícone do próprio app; fora de LOGOS, que lista as IAs.
const APP: (&str, &[u8]) = ("AiBar", include_bytes!("../Assets/icone.png"));

thread_local! {
    // O GDI+ lê o PNG aos poucos: a origem precisa viver junto com a imagem.
    static LOADED: RefCell<HashMap<&'static str, (*mut GpBitmap, IStream)>> = RefCell::new(HashMap::new());
}

pub fn logo(name: &str) -> Option<*mut GpBitmap> {
    let (name, bytes) = LOGOS.iter().chain([&APP]).find(|(n, _)| *n == name)?;
    LOADED.with_borrow_mut(|m| {
        if let Some((b, _)) = m.get(name) { return Some(*b); }
        let stream = unsafe { SHCreateMemStream(Some(bytes)) }?;
        let mut b = null_mut();
        unsafe { GdipCreateBitmapFromStream(&stream, &mut b); }
        if b.is_null() { return None; }
        m.insert(name, (b, stream));
        Some(b)
    })
}
