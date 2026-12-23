//! Janela de configurações: controles nativos (teclado e leitor de tela funcionam), com desenho no estilo do Windows 11.
use crate::{app, claude, draw::{color, face, logo, Align::*, Canvas, Font, LOGOS}, native, settings::{self, AUTO, CLOCK, MANUAL}, update, usage};
use std::cell::{Cell, RefCell};
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{
    Foundation::*, Graphics::Gdi::*,
    UI::{Controls::*, HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow}, Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
}};

const WIDTH: f64 = 480.0;
const EDGE: f64 = 20.0; // margem da janela
const ROW: f64 = 40.0;
/// Textos (STATIC), pelo id: sobre o fundo ou sobre um painel, normal ou discreto.
const ON_BACK: usize = 0;
const ON_BACK_DIM: usize = 1;
const ON_PANEL: usize = 2;
const ON_PANEL_DIM: usize = 3;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);

#[derive(Clone, PartialEq)]
enum Item { Ai(String), Simple, Advanced, Together, Apart, Position(u8), PositionHint, Startup, Claude, AutoUpdate, CheckNow, Status, Quit }

thread_local! {
    static WINDOW: Cell<HWND> = Cell::new(HWND::default());
    static ITEMS: RefCell<Vec<(Item, HWND)>> = const { RefCell::new(vec![]) };
    static LIGHT: Cell<bool> = const { Cell::new(false) };
    /// Normal, discreta, título de seção e nome do app.
    static FONTS: Cell<[HFONT; 4]> = Cell::new([HFONT::default(); 4]);
    static BACK: Cell<HBRUSH> = Cell::new(HBRUSH::default());
    static PANEL: Cell<HBRUSH> = Cell::new(HBRUSH::default());
    /// Topo e altura de cada painel, em DIP.
    static PANELS: RefCell<Vec<(f64, f64)>> = const { RefCell::new(vec![]) };
}

pub fn window() -> Option<HWND> { Some(WINDOW.get()).filter(|h| !h.is_invalid()) }

pub fn open() {
    unsafe {
        if window().is_none() {
            app::register(w!("AiBar.Settings"), Some(proc));
            let light = native::is_light(w!("AppsUseLightTheme"));
            LIGHT.set(light);
            let _ = DeleteObject(BACK.replace(CreateSolidBrush(COLORREF(back_color() & 0xFF_FFFF))).into());
            let _ = DeleteObject(PANEL.replace(CreateSolidBrush(COLORREF(panel_color() & 0xFF_FFFF))).into());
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
    let font = |bold: bool, size: f64| unsafe {
        CreateFontW(-(size * k).round() as i32, 0, 0, 0, if bold { 600 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, &HSTRING::from(face(size, bold)))
    };
    let fonts = [font(false, 14.0), font(false, 12.0), font(true, 14.0), font(true, 22.0)];
    let old = FONTS.replace(fonts);
    let add = |class: PCWSTR, text: &str, style: u32, (x, y, w, hgt): (f64, f64, f64, f64), font: usize, id: usize| unsafe {
        let c = CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            (x * k) as i32, (y * k) as i32, (w * k) as i32, (hgt * k) as i32, Some(h), Some(HMENU(id as _)), None, None).unwrap_or_default();
        SendMessageW(c, WM_SETFONT, Some(WPARAM(fonts[font].0 as usize)), Some(LPARAM(0)));
        c
    };
    let label = |text: &str, x: f64, y: f64, w: f64, hgt: f64, font: usize, id: usize| add(w!("STATIC"), text, 0x200 | 0x4000 /* SS_CENTERIMAGE | SS_ENDELLIPSIS */, (x, y, w, hgt), font, id);
    let mut items: Vec<(Item, HWND)> = vec![];
    let mut button = |item: Item, text: &str, style: u32, area: (f64, f64, f64, f64)| {
        let c = add(w!("BUTTON"), text, style, area, 0, 100);
        items.push((item, c));
    };
    let mut panels = vec![];
    let (inner, row_w) = (EDGE + 16.0, WIDTH - 2.0 * EDGE - 8.0);
    let check = BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0;

    // Cabeçalho; o ícone é desenhado em `backdrop`.
    label("AiBar", EDGE + 52.0, 14.0, 300.0, 30.0, 3, ON_BACK);
    label("O uso das suas IAs na barra de tarefas", EDGE + 52.0, 42.0, 360.0, 18.0, 1, ON_BACK_DIM);
    let mut y = 76.0;

    let mut names: Vec<String> = LOGOS.iter().map(|(n, _)| n.to_string()).collect();
    for u in usage::read_all() { if !names.contains(&u.name) { names.push(u.name); } }
    label("IAs na barra", EDGE, y, 300.0, 20.0, 2, ON_BACK);
    y += 26.0;
    let top = y;
    y += 4.0;
    for n in names {
        button(Item::Ai(n.clone()), &n, check, (EDGE + 4.0, y, row_w, ROW));
        y += ROW;
    }
    panels.push((top, y + 4.0 - top));
    y += 18.0;

    label("Aparência", EDGE, y, 300.0, 20.0, 2, ON_BACK);
    y += 26.0;
    let top = y;
    y += 4.0;
    let choices: [(&str, &[(Item, &str)]); 3] = [
        ("Mostrar", &[(Item::Simple, "Só a sessão"), (Item::Advanced, "Sessão e semana")]),
        ("Cartões", &[(Item::Together, "Juntos"), (Item::Apart, "Separados")]),
        ("Posição", &[(Item::Position(AUTO), "Automática"), (Item::Position(CLOCK), "Relógio"), (Item::Position(MANUAL), "Manual")]),
    ];
    let (seg_x, seg_w) = (EDGE + 108.0, WIDTH - 2.0 * EDGE - 108.0 - 12.0);
    for (title, options) in choices {
        label(title, inner, y, 88.0, ROW, 0, ON_PANEL);
        let each = (seg_w - 4.0 * (options.len() - 1) as f64) / options.len() as f64;
        for (i, (item, text)) in options.iter().enumerate() {
            let group = if i == 0 { WS_GROUP.0 | WS_TABSTOP.0 } else { 0 };
            button(item.clone(), text, BS_AUTORADIOBUTTON as u32 | group, (seg_x + i as f64 * (each + 4.0), y + 5.0, each, ROW - 10.0));
        }
        y += ROW;
    }
    let position_hint = label("", seg_x, y - 2.0, seg_w, 20.0, 1, ON_PANEL_DIM);
    y += 24.0;
    panels.push((top, y + 4.0 - top));
    y += 18.0;

    label("Geral", EDGE, y, 300.0, 20.0, 2, ON_BACK);
    y += 26.0;
    let top = y;
    y += 4.0;
    for (i, (item, text)) in [(Item::Startup, "Iniciar com o Windows"), (Item::Claude, "Receber o uso do Claude Code"), (Item::AutoUpdate, "Atualizar o AiBar sozinho")].into_iter().enumerate() {
        button(item, text, check | if i == 0 { WS_GROUP.0 } else { 0 }, (EDGE + 4.0, y, row_w, ROW));
        y += ROW;
    }
    let status = label("", inner, y, WIDTH - 2.0 * EDGE - 16.0 - 12.0 - 120.0 - 8.0, ROW, 1, ON_PANEL_DIM);
    button(Item::CheckNow, "Procurar agora", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, (WIDTH - EDGE - 12.0 - 120.0, y + 5.0, 120.0, ROW - 10.0));
    y += ROW;
    label("Os cartões somem até você abrir de novo", inner, y, WIDTH - 2.0 * EDGE - 16.0 - 12.0 - 120.0 - 8.0, ROW, 1, ON_PANEL_DIM);
    button(Item::Quit, "Encerrar o AiBar", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, (WIDTH - EDGE - 12.0 - 120.0, y + 5.0, 120.0, ROW - 10.0));
    y += ROW;
    panels.push((top, y + 4.0 - top));
    y += 4.0 + EDGE;

    items.push((Item::PositionHint, position_hint));
    items.push((Item::Status, status));
    ITEMS.set(items);
    PANELS.set(panels);
    for f in old { unsafe { let _ = DeleteObject(f.into()); } }
    sync();
    y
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
            Item::CheckNow | Item::Quit => continue,
            Item::PositionHint => {
                let text = match s.position { CLOCK => "Ao lado do relógio", MANUAL => "Arraste os cartões para onde quiser", _ => "Do lado dos ícones com mais espaço" };
                unsafe { let _ = SetWindowTextW(h, &HSTRING::from(text)); }
                continue;
            }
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
        Item::Quit => return unsafe { PostQuitMessage(0) },
        Item::Status | Item::PositionHint => Ok(()),
    };
    if let Err(e) = result { native::warn(Some(owner), &e); }
    sync();
    crate::wake_pollers();
    app::refresh();
}

// ---------- desenho ----------

fn text_color() -> u32 { if LIGHT.get() { 0xFF1B_1B1B } else { 0xFFFF_FFFF } }
fn dim_color() -> u32 { if LIGHT.get() { 0xFF5F_5F5F } else { 0xFFB4_B4B4 } }
fn back_color() -> u32 { if LIGHT.get() { 0xFFF3_F3F3 } else { 0xFF20_2020 } }
fn panel_color() -> u32 { if LIGHT.get() { 0xFFFD_FDFD } else { 0xFF2B_2B2B } }
fn edge_color() -> u32 { if LIGHT.get() { 0xFFE2_E2E2 } else { 0xFF3A_3A3A } }

/// Fundo da janela: painéis e ícone do cabeçalho.
unsafe fn backdrop(h: HWND, dc: HDC) {
    let mut r = RECT::default();
    let _ = GetClientRect(h, &mut r);
    FillRect(dc, &r, BACK.get());
    let k = GetDpiForWindow(h) as f64 / 96.0;
    let c = Canvas::on(dc, k);
    PANELS.with_borrow(|p| for &(y, hgt) in p { c.round_rect(EDGE, y, WIDTH - 2.0 * EDGE, hgt, 8.0, panel_color(), Some(edge_color())); });
    drop(c);
    let size = (40.0 * k).round() as i32;
    if let Ok(i) = LoadImageW(Some(app::instance()), PCWSTR(1 as _), IMAGE_ICON, size, size, IMAGE_FLAGS(0)) {
        let _ = DrawIconEx(dc, (EDGE * k).round() as i32, (19.0 * k).round() as i32, HICON(i.0), size, size, 0, None, DI_NORMAL);
        let _ = DestroyIcon(HICON(i.0));
    }
}

unsafe fn paint(d: &NMCUSTOMDRAW) {
    let h = d.hdr.hwndFrom;
    let k = GetDpiForWindow(h) as f64 / 96.0;
    let (w, hgt) = ((d.rc.right - d.rc.left) as f64 / k, (d.rc.bottom - d.rc.top) as f64 / k);
    let light = LIGHT.get();
    let Some(item) = ITEMS.with_borrow(|i| i.iter().find(|i| i.1 == h).map(|i| i.0.clone())) else { return };
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, &mut buf) as usize;
    let text = String::from_utf16_lossy(&buf[..n]);
    let (hot, pressed) = (d.uItemState.contains(CDIS_HOT), d.uItemState.contains(CDIS_SELECTED));
    // O roxo da logo; mais claro no tema escuro, para manter o contraste.
    let (accent, on_accent) = if light { (color("#7C3AED"), 0xFFFF_FFFF) } else { (color("#A78BFA"), 0xFF1B_1B1B) };
    let hover = if light { 0xFFF1_F1F1 } else { 0xFF35_3535 };
    let on = SendMessageW(h, BM_GETCHECK, None, None).0 == 1;
    FillRect(d.hdc, &d.rc, PANEL.get());
    let c = Canvas::on(d.hdc, k);
    let font = Font { size: 14.0, bold: false };
    match &item {
        Item::Ai(_) | Item::Startup | Item::Claude | Item::AutoUpdate => {
            if hot { c.round_rect(0.0, 0.0, w, hgt, 5.0, hover, None); }
            let mut x = 12.0;
            if let Item::Ai(name) = &item { if let Some(img) = logo(name) { c.image(img, x, (hgt - 22.0) / 2.0, 22.0); x += 32.0; } }
            c.text(&text, x, 0.0, w - x - 60.0, hgt, font, text_color(), Left);
            let (sx, sy) = (w - 48.0, (hgt - 20.0) / 2.0);
            let off = if light { 0xFF76_7676 } else { 0xFF9E_9E9E };
            c.round_rect(sx, sy, 40.0, 20.0, 10.0, if on { accent } else { panel_color() }, (!on).then_some(off));
            c.round_rect(sx + if on { 24.0 } else { 4.0 }, sy + 4.0, 12.0, 12.0, 6.0, if on { on_accent } else { off }, None);
        }
        _ => {
            let face = if hot || pressed { hover } else if light { 0xFFF7_F7F7 } else { 0xFF30_3030 };
            c.round_rect(0.0, 0.0, w, hgt, 5.0, if on { accent } else { face }, (!on).then_some(if light { 0xFFD0_D0D0 } else { 0xFF48_4848 }));
            c.text(&text, 0.0, 0.0, w, hgt, Font { bold: on, ..font }, if on { on_accent } else if pressed { dim_color() } else { text_color() }, Center);
        }
    }
    drop(c);
    // Contorno de foco só para quem está usando o teclado.
    if d.uItemState.contains(CDIS_FOCUS) && SendMessageW(h, WM_QUERYUISTATE, None, None).0 as u32 & UISF_HIDEFOCUS == 0 {
        SetTextColor(d.hdc, COLORREF(text_color() & 0xFF_FFFF));
        SetBkColor(d.hdc, COLORREF(panel_color() & 0xFF_FFFF));
        let _ = DrawFocusRect(d.hdc, &d.rc);
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            backdrop(h, HDC(wp.0 as _));
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let dc = HDC(wp.0 as _);
            let id = GetDlgCtrlID(HWND(lp.0 as _)) as usize;
            SetTextColor(dc, COLORREF(if matches!(id, ON_BACK_DIM | ON_PANEL_DIM) { dim_color() } else { text_color() } & 0xFF_FFFF));
            SetBkMode(dc, TRANSPARENT);
            LRESULT(if id < ON_PANEL { BACK.get() } else { PANEL.get() }.0 as isize)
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
