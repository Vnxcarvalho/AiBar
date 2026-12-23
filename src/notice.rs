//! Card de versão nova, acima da barra de tarefas. Roda na thread principal.
use crate::{app, draw::{color, fade, logo, Align::*, Canvas, Font, Layer}, native, update::{self, Notice}};
use std::cell::{Cell, RefCell};
use windows::{core::w, Win32::{Foundation::*, UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

const WIDTH: f64 = 328.0;
const EDGE: f64 = 16.0;
const TEXT_X: f64 = 64.0;
const BUTTON_H: f64 = 32.0;
const BUTTON_W: f64 = (WIDTH - 2.0 * EDGE - 8.0) / 2.0;

thread_local! {
    static WINDOW: Cell<HWND> = Cell::new(HWND::default());
    /// Botão sob o mouse: 0 = atualizar, 1 = depois.
    static HOT: Cell<Option<usize>> = const { Cell::new(None) };
    static SCALE: Cell<f64> = const { Cell::new(1.0) };
    /// Topo dos botões, em DIP; `None` enquanto a atualização está em andamento.
    static BUTTONS: Cell<Option<f64>> = const { Cell::new(None) };
    static DRAWN: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn hide() {
    DRAWN.take();
    let h = WINDOW.get();
    if !h.is_invalid() { unsafe { let _ = ShowWindow(h, SW_HIDE); } }
}

/// Mostra, atualiza ou esconde o card conforme a situação atual.
pub fn refresh() {
    let Some((scale, light, fullscreen)) = app::look() else { return };
    let Some(n) = update::notice().filter(|_| !fullscreen) else { return hide() };
    let text = update::notice_text(&n);
    let work = native::primary().1;
    let key = format!("{n:?}{text}{scale}{light}{:?}{work:?}", HOT.get());
    if DRAWN.with_borrow(|d| *d == key) { return; }
    if WINDOW.get().is_invalid() {
        app::register(w!("AiBar.Notice"), Some(proc));
        WINDOW.set(app::overlay(w!("AiBar.Notice"), "AiBar: versão nova", WINDOW_EX_STYLE(0)));
    }
    let Some(ruler) = Layer::new(1, 1, scale) else { return };
    let dip = paint(ruler.canvas.as_ref().unwrap(), &n, &text, light, None);
    let (w, h) = ((WIDTH * scale).round() as i32, (dip * scale).round() as i32);
    let Some(layer) = Layer::new(w, h, scale) else { return };
    paint(layer.canvas.as_ref().unwrap(), &n, &text, light, Some(dip));
    SCALE.set(scale);
    BUTTONS.set((!n.busy).then_some(dip - EDGE - BUTTON_H));
    let gap = (12.0 * scale) as i32;
    layer.present(WINDOW.get(), work.right - w - gap, work.bottom - h - gap);
    unsafe {
        let _ = ShowWindow(WINDOW.get(), SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(WINDOW.get(), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    }
    DRAWN.set(key);
}

/// Devolve a altura; sem `height`, só mede.
fn paint(c: &Canvas, n: &Notice, text: &str, light: bool, height: Option<f64>) -> f64 {
    let ink = |opacity| fade(if light { 0x1B1B1B } else { 0xFFFFFF }, opacity);
    let line = if light { 0xFFD5D5D5 } else { 0xFF454545 };
    if let Some(h) = height {
        c.round_rect(0.0, 0.0, WIDTH, h, 8.0, if light { 0xFFF9F9F9 } else { 0xFF2B2B2B }, Some(line));
        if let Some(img) = logo("AiBar") { c.image(img, EDGE, EDGE, 36.0); }
        let title = if n.error.is_some() { "Não foi possível atualizar".into() } else { format!("AiBar {} disponível", n.version) };
        c.text(&title, TEXT_X, EDGE - 2.0, WIDTH - TEXT_X - EDGE, 20.0, Font { size: 14.0, bold: true }, ink(1.0), Left);
    }
    let mut y = EDGE + 20.0;
    y += c.paragraph(text, TEXT_X, y, WIDTH - TEXT_X - EDGE, Font { size: 12.5, bold: false }, height.map(|_| ink(0.8)));
    y = y.max(EDGE + 36.0);
    if !n.busy {
        y += 14.0;
        if height.is_some() {
            let (accent, on_accent) = if light { ("#7C3AED", 0xFFFF_FFFF) } else { ("#A78BFA", 0xFF1B_1B1B) };
            let hot = |i| HOT.get() == Some(i);
            c.round_rect(EDGE, y, BUTTON_W, BUTTON_H, 5.0, color(match (hot(0), light) { (false, _) => accent, (true, true) => "#6D28D9", (true, false) => "#B9A3FB" }), None);
            c.text(if n.error.is_some() { "Tentar de novo" } else { "Atualizar agora" }, EDGE, y, BUTTON_W, BUTTON_H, Font { size: 13.0, bold: true }, on_accent, Center);
            let x = EDGE + BUTTON_W + 8.0;
            c.round_rect(x, y, BUTTON_W, BUTTON_H, 5.0, match (hot(1), light) { (true, true) => 0xFFECECEC, (false, true) => 0xFFFFFFFF, (true, false) => 0xFF404040, (false, false) => 0xFF353535 }, Some(line));
            c.text("Depois", x, y, BUTTON_W, BUTTON_H, Font { size: 13.0, bold: false }, ink(1.0), Center);
        }
        y += BUTTON_H;
    }
    y + EDGE
}

fn button_at(lp: LPARAM) -> Option<usize> {
    let k = SCALE.get();
    let (x, y) = ((lp.0 as i16) as f64 / k, ((lp.0 >> 16) as i16) as f64 / k);
    let top = BUTTONS.get()?;
    if y < top || y >= top + BUTTON_H { return None; }
    (0..2).find(|&i| { let left = EDGE + i as f64 * (BUTTON_W + 8.0); x >= left && x < left + BUTTON_W })
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            HOT.set(button_at(lp));
            refresh();
        }
        WM_MOUSELEAVE => { HOT.set(None); refresh(); }
        WM_LBUTTONUP => {
            match button_at(lp) { Some(0) => update::install(), Some(_) => update::postpone(), None => {} }
            refresh();
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}
