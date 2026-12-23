//! Janela de configurações: controles nativos (teclado e leitor de tela funcionam), com desenho no estilo do Windows 11.
use crate::{app, claude, draw::{color, logo, Align::*, Canvas, Font, LOGOS}, native, settings::{self, AUTO, CLOCK, MANUAL}, update, usage};
use std::cell::{Cell, RefCell};
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{
    Foundation::*, Graphics::Gdi::*,
    UI::{Controls::*, HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow}, Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
}};

const WIDTH: f64 = 440.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);

#[derive(Clone, PartialEq)]
enum Item { Ai(String), Simple, Advanced, Together, Apart, Position(u8), Startup, Claude, AutoUpdate, CheckNow, Status }

thread_local! {
    static WINDOW: Cell<HWND> = Cell::new(HWND::default());
    static ITEMS: RefCell<Vec<(Item, HWND)>> = const { RefCell::new(vec![]) };
    static LIGHT: Cell<bool> = const { Cell::new(false) };
    static FONTS: Cell<(HFONT, HFONT)> = Cell::new((HFONT::default(), HFONT::default()));
    static BACK: Cell<HBRUSH> = Cell::new(HBRUSH::default());
}

pub fn window() -> Option<HWND> { Some(WINDOW.get()).filter(|h| !h.is_invalid()) }

pub fn open() {
    unsafe {
        if window().is_none() {
            app::register(w!("AiBar.Settings"), Some(proc));
            let light = native::is_light(w!("AppsUseLightTheme"));
            LIGHT.set(light);
            let _ = DeleteObject(BACK.replace(CreateSolidBrush(COLORREF(if light { 0xF3F3F3 } else { 0x202020 }))).into());
            let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("AiBar.Settings"), w!("Configurações do AiBar"), STYLE, 0, 0, 100, 100, None, None, None, None) else { return };
            WINDOW.set(h);
            native::dark_title(h, !light);
            // Ícone 1 do próprio .exe (build.rs), no tamanho certo para a barra de tarefas e para o título.
            for (kind, x, y) in [(ICON_BIG, SM_CXICON, SM_CYICON), (ICON_SMALL, SM_CXSMICON, SM_CYSMICON)] {
                if let Ok(i) = LoadImageW(Some(app::instance()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(x), GetSystemMetrics(y), LR_SHARED) {
                    SendMessageW(h, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(i.0 as isize)));
                }
            }
            let height = build(h, GetDpiForSystem());
            let (_, work) = native::primary();
            let size = frame(GetDpiForSystem(), height);
            let _ = SetWindowPos(h, None, work.left + (work.right - work.left - size.0) / 2, work.top + ((work.bottom - work.top - size.1) / 2).max(0), size.0, size.1, SWP_NOZORDER);
            if let Some(first) = ITEMS.with_borrow(|i| i.first().map(|i| i.1)) { let _ = SetFocus(Some(first)); }
        }
        let h = WINDOW.get();
        let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(h);
    }
}

fn frame(dpi: u32, height: f64) -> (i32, i32) {
    let k = dpi as f64 / 96.0;
    let mut r = RECT { left: 0, top: 0, right: (WIDTH * k) as i32, bottom: (height * k) as i32 };
    unsafe { let _ = AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), dpi); }
    (r.right - r.left, r.bottom - r.top)
}

/// Cria os controles e devolve a altura usada, em DIP.
fn build(h: HWND, dpi: u32) -> f64 {
    let k = dpi as f64 / 96.0;
    let font = |name, weight, size: f64| unsafe {
        CreateFontW(-(size * k).round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, name)
    };
    let old = FONTS.replace((font(w!("Segoe UI"), 400, 12.0), font(w!("Segoe UI Semibold"), 600, 15.0)));
    let mut y = 16.0;
    let mut items = vec![];
    let add = |class: PCWSTR, text: &str, style: u32, x: f64, y: f64, w: f64, hgt: f64, bold: bool, id: usize| unsafe {
        let c = CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            (x * k) as i32, (y * k) as i32, (w * k) as i32, (hgt * k) as i32, Some(h), Some(HMENU(id as _)), None, None).unwrap_or_default();
        let f = if bold { FONTS.get().1 } else { FONTS.get().0 };
        SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(0)));
        c
    };
    let mut names: Vec<String> = LOGOS.iter().map(|(n, _)| n.to_string()).collect();
    for u in usage::read_all() { if !names.contains(&u.name) { names.push(u.name); } }

    let check = BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0;
    let radio = BS_AUTORADIOBUTTON as u32;
    let first = WS_GROUP.0 | WS_TABSTOP.0;
    let sections: Vec<(&str, Vec<(Item, String, u32)>)> = vec![
        ("IAs na barra", names.into_iter().map(|n| (Item::Ai(n.clone()), n, check)).collect()),
        ("Exibição", vec![(Item::Simple, "Simples: só a sessão (5 horas)".into(), radio | first), (Item::Advanced, "Avançada: sessão e limite semanal".into(), radio)]),
        ("Cartões", vec![(Item::Together, "Juntos, em um só cartão".into(), radio | first), (Item::Apart, "Separados: cada IA pode ser movida sozinha".into(), radio)]),
        ("Posição", vec![(Item::Position(AUTO), "Automática: do lado dos ícones com mais espaço".into(), radio | first),
            (Item::Position(CLOCK), "Ao lado do relógio".into(), radio), (Item::Position(MANUAL), "Onde eu soltar: à esquerda ou à direita dos ícones".into(), radio)]),
        ("Geral", vec![(Item::Startup, "Iniciar com o Windows".into(), check | WS_GROUP.0), (Item::Claude, "Receber o uso do Claude Code".into(), check)]),
        ("Atualizações", vec![(Item::AutoUpdate, "Atualizar o AiBar sozinho".into(), check)]),
    ];
    for (n, (title, rows)) in sections.into_iter().enumerate() {
        if n > 0 { y += 16.0; }
        add(w!("STATIC"), title, 0, 24.0, y, WIDTH - 48.0, 22.0, true, 0);
        y += 27.0;
        for (item, text, style) in rows {
            let c = add(w!("BUTTON"), &text, style, 24.0, y, WIDTH - 48.0, 26.0, false, 100 + items.len());
            items.push((item, c));
            y += 26.0;
        }
    }
    y += 8.0;
    let c = add(w!("BUTTON"), "Procurar agora", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 24.0, y, 120.0, 30.0, false, 100 + items.len());
    items.push((Item::CheckNow, c));
    let c = add(w!("STATIC"), "", 0x200 | 0x4000 /* SS_CENTERIMAGE | SS_ENDELLIPSIS */, 156.0, y, WIDTH - 180.0, 30.0, false, 0);
    items.push((Item::Status, c));
    ITEMS.set(items);
    unsafe { let _ = DeleteObject(old.0.into()); let _ = DeleteObject(old.1.into()); }
    sync();
    y + 30.0 + 22.0
}

/// Reflete as preferências atuais nos controles.
pub fn sync() {
    if window().is_none() { return; }
    let s = settings::get().clone();
    for (item, h) in ITEMS.with_borrow(|i| i.clone()) {
        let on = match &item {
            Item::Ai(n) => s.shows(n),
            Item::Simple => !s.advanced, Item::Advanced => s.advanced,
            Item::Together => !s.separate, Item::Apart => s.separate,
            Item::Position(p) => s.position == *p,
            Item::Startup => settings::starts_with_windows(),
            Item::Claude => claude::connected(),
            Item::AutoUpdate => s.auto_update,
            Item::CheckNow => continue,
            Item::Status => { unsafe { let _ = SetWindowTextW(h, &HSTRING::from(update::status())); } continue; }
        };
        unsafe { SendMessageW(h, BM_SETCHECK, Some(WPARAM(on as usize)), None); }
    }
}

fn clicked(owner: HWND, item: Item, on: bool) {
    let set = |f: &dyn Fn(&mut settings::Settings)| { let s = { let mut s = settings::get(); f(&mut s); s.clone() }; s.save(); Ok(()) };
    let result = match &item {
        Item::Ai(n) => set(&|s| s.show(n, on)),
        Item::Simple | Item::Advanced => set(&|s| s.advanced = item == Item::Advanced),
        Item::Together | Item::Apart => set(&|s| s.separate = item == Item::Apart),
        Item::Position(p) => set(&|s| s.position = *p),
        Item::Startup => settings::set_start_with_windows(on),
        Item::Claude => if on { claude::connect() } else { claude::disconnect() },
        Item::AutoUpdate => set(&|s| s.auto_update = on),
        Item::CheckNow => { update::check_now(); Ok(()) }
        Item::Status => Ok(()),
    };
    if let Err(e) = result { native::warn(Some(owner), &e); }
    sync();
    crate::wake_pollers();
    app::refresh();
}

// ---------- desenho ----------

fn text_color() -> u32 { if LIGHT.get() { 0xFF1B_1B1B } else { 0xFFFF_FFFF } }

unsafe fn paint(d: &NMCUSTOMDRAW) {
    let h = d.hdr.hwndFrom;
    let k = GetDpiForWindow(h) as f64 / 96.0;
    let (w, hgt) = ((d.rc.right - d.rc.left) as f64 / k, (d.rc.bottom - d.rc.top) as f64 / k);
    let light = LIGHT.get();
    let item = ITEMS.with_borrow(|i| i.iter().find(|i| i.1 == h).map(|i| i.0.clone()));
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, &mut buf) as usize;
    let text = String::from_utf16_lossy(&buf[..n]);
    let (hot, pressed) = (d.uItemState.contains(CDIS_HOT), d.uItemState.contains(CDIS_SELECTED));
    let accent = color(if light { "#0067C0" } else { "#4CC2FF" });
    let (edge, face) = if light { (0xFF8A8A8A, if hot { 0xFFEAEAEA } else { 0xFFFBFBFB }) } else { (0xFF9A9A9A, if hot { 0xFF383838 } else { 0xFF2A2A2A }) };
    FillRect(d.hdc, &d.rc, BACK.get());
    let c = Canvas::on(d.hdc, k);
    let font = Font { size: 13.0, bold: false };
    if item == Some(Item::CheckNow) {
        c.round_rect(0.0, 0.0, w, hgt, 5.0, if pressed { edge & 0x40FF_FFFF } else { face }, Some(if light { 0xFFCCCCCC } else { 0xFF454545 }));
        c.text(&text, 0.0, 0.0, w, hgt, font, text_color(), Center);
    } else {
        let on = SendMessageW(h, BM_GETCHECK, None, None).0 == 1;
        let round = !matches!(item, Some(Item::Ai(_) | Item::Startup | Item::Claude | Item::AutoUpdate));
        let y = (hgt - 18.0) / 2.0;
        c.round_rect(2.0, y, 18.0, 18.0, if round { 9.0 } else { 4.0 }, if on { accent } else { face }, (!on).then_some(edge));
        let mark = if light { 0xFFFF_FFFF } else { 0xFF00_0000 };
        if on && round { c.round_rect(7.0, y + 5.0, 8.0, 8.0, 4.0, mark, None); }
        if on && !round { c.line(mark, 1.6, &[(6.5, y + 9.2), (9.6, y + 12.2), (15.6, y + 6.2)]); }
        let mut x = 30.0;
        if let Some(Item::Ai(name)) = &item { if let Some(img) = logo(name) { c.image(img, x, (hgt - 20.0) / 2.0, 20.0); x += 28.0; } }
        c.text(&text, x, 0.0, w - x, hgt, font, text_color(), Left);
    }
    drop(c);
    // Contorno de foco só para quem está usando o teclado.
    if d.uItemState.contains(CDIS_FOCUS) && SendMessageW(h, WM_QUERYUISTATE, None, None).0 as u32 & UISF_HIDEFOCUS == 0 {
        SetTextColor(d.hdc, COLORREF(text_color() & 0xFF_FFFF));
        SetBkColor(d.hdc, COLORREF(if light { 0xF3F3F3 } else { 0x202020 }));
        let _ = DrawFocusRect(d.hdc, &d.rc);
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            FillRect(HDC(wp.0 as _), &r, BACK.get());
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let dc = HDC(wp.0 as _);
            SetTextColor(dc, COLORREF(text_color() & 0xFF_FFFF));
            SetBkMode(dc, TRANSPARENT);
            LRESULT(BACK.get().0 as isize)
        }
        WM_NOTIFY => {
            let hdr = &*(lp.0 as *const NMHDR);
            if hdr.code == NM_CUSTOMDRAW {
                let d = &*(lp.0 as *const NMCUSTOMDRAW);
                if d.dwDrawStage == CDDS_PREPAINT { paint(d); return LRESULT(CDRF_SKIPDEFAULT as isize); }
            }
            LRESULT(0)
        }
        WM_COMMAND if wp.0 >> 16 == BN_CLICKED as usize && lp.0 != 0 => {
            let c = HWND(lp.0 as _);
            let on = SendMessageW(c, BM_GETCHECK, None, None).0 == 1;
            if let Some(item) = ITEMS.with_borrow(|i| i.iter().find(|i| i.1 == c).map(|i| i.0.clone())) { clicked(h, item, on); }
            LRESULT(0)
        }
        // Esc
        WM_COMMAND if wp.0 & 0xFFFF == IDCANCEL.0 as usize => { let _ = DestroyWindow(h); LRESULT(0) }
        WM_DPICHANGED => {
            for (_, c) in ITEMS.take() { let _ = c; }
            while let Ok(c) = GetWindow(h, GW_CHILD) { if DestroyWindow(c).is_err() { break; } }
            let dpi = (wp.0 & 0xFFFF) as u32;
            let size = frame(dpi, build(h, dpi));
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, size.0, size.1, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = InvalidateRect(Some(h), None, true);
            LRESULT(0)
        }
        WM_DESTROY => { WINDOW.set(HWND::default()); ITEMS.take(); update::apply_if_ready_later(); LRESULT(0) }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
