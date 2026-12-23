//! Controla os cartões: quais existem, o que mostram e onde ficam. Tudo aqui roda na thread principal.
use crate::{claude, draw::{self, Layer}, layout::{self, Zones, PAD}, native, notice, settings::{self, CLOCK, MANUAL}, settings_window, taskbar, update, usage::{self, Usage}, views::{self, Theme}};
use std::{cell::RefCell, sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst}, time::{Duration, Instant}};
use windows::{core::{w, PCWSTR}, Win32::{
    Foundation::*, System::LibraryLoader::GetModuleHandleW,
    UI::{Accessibility::{SetWinEventHook, HWINEVENTHOOK}, Controls::WM_MOUSELEAVE, HiDpi::GetDpiForSystem, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
}};

const MAX_STRETCH: f64 = 80.0;
const MAX_WIDTH: f64 = 230.0; // largura máxima por IA
const WM_REFRESH: u32 = WM_APP;
pub const WM_UPDATE_STATUS: u32 = WM_APP + 1;
pub const WM_UPDATE_READY: u32 = WM_APP + 2;
const HEARTBEAT: usize = 1;
const SLIDE: usize = 2;

struct Card {
    /// Identifica a posição salva: nome da IA, ou "*" quando estão juntas.
    key: String,
    hwnd: HWND,
    usage: Vec<Usage>,
    drawn: String,
    width: i32,
    height: i32,
    /// Borda direita na tela (px). Mudanças deslizam, como os ícones da barra.
    target: i32,
    at: f64,
    placed: bool,
    visible: bool,
    hover: bool,
    /// Durante o arraste: mouse e borda direita no início.
    drag: Option<(i32, i32)>,
    moved: bool,
}

impl Card {
    fn center(&self) -> i32 { self.target - self.width / 2 }

    fn go(&mut self, right: i32) -> bool {
        self.target = right;
        if !self.placed || self.drag.is_some() { self.placed = true; self.at = right as f64; }
        self.at as i32 != right
    }

    fn origin(&self) -> (i32, i32) {
        let (mon, work) = native::primary();
        // Sem barra visível: logo acima da borda da área útil.
        let y = native::taskbar(&mon).map_or(work.bottom - self.height - 4, |b| b.rect.top + (b.rect.bottom - b.rect.top - self.height) / 2);
        ((self.at.round() as i32 - self.width).clamp(mon.left, (mon.right - self.width).max(mon.left)), y)
    }

    fn place(&self) {
        let (x, y) = self.origin();
        // TOPMOST de novo a cada vez: a barra de tarefas também é topmost e sobe ao ser clicada.
        unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER); }
    }
}

struct App {
    main: HWND,
    popup: HWND,
    /// Na ordem das IAs.
    cards: Vec<Card>,
    zones: Zones,
    widest_is_left: bool,
    started: Instant,
    scale: f64,
    light: bool,
    fullscreen: bool,
    beats: u32,
    ruler: Layer,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
static MAIN: AtomicIsize = AtomicIsize::new(0);
static PENDING: AtomicBool = AtomicBool::new(false);

/// `None` se o app já estiver em uso: acontece quando o Windows chama a janela no meio de uma operação nossa.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

pub fn post(msg: u32) -> bool {
    let h = MAIN.load(SeqCst);
    h != 0 && unsafe { PostMessageW(Some(HWND(h as _)), msg, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Pede para reler e redesenhar; vários avisos seguidos viram um só. Pode ser chamado de qualquer thread.
pub fn refresh() {
    // Se a janela principal ainda não existe, desfaz a marca: senão os próximos avisos seriam ignorados.
    if !PENDING.swap(true, SeqCst) && !post(WM_REFRESH) { PENDING.store(false, SeqCst); }
}

pub fn instance() -> HINSTANCE { unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default() }

pub fn register(class: PCWSTR, proc: WNDPROC) {
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: proc, hInstance: instance(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() }); }
}

pub fn overlay(class: PCWSTR, title: &str, extra: WINDOW_EX_STYLE) -> HWND {
    // Fora do Alt+Tab (TOOLWINDOW) e sem roubar o foco (NOACTIVATE).
    let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | extra;
    unsafe { CreateWindowExW(style, class, &windows::core::HSTRING::from(title), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance()), None) }.unwrap_or_default()
}

pub fn start() {
    register(w!("AiBar.Main"), Some(main_proc));
    register(w!("AiBar.Card"), Some(card_proc));
    unsafe {
        // Janela comum, nunca exibida: só as de nível superior recebem os avisos de tema e de tela.
        let main = CreateWindowExW(WS_EX_TOOLWINDOW, w!("AiBar.Main"), w!("AiBar"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance()), None).expect("janela principal");
        MAIN.store(main.0 as isize, SeqCst);
        let popup = overlay(w!("AiBar.Card"), "AiBar detalhes", WS_EX_TRANSPARENT);
        APP.set(Some(App {
            main, popup, cards: vec![], zones: Zones::default(), widest_is_left: true, started: Instant::now(), scale: GetDpiForSystem().max(96) as f64 / 96.0,
            light: false, fullscreen: false, beats: 0, ruler: Layer::new(1, 1, 1.0).expect("GDI+"),
        }));
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        // Só o que não gera aviso: tela cheia (barato, a cada 2s) e limites que renovaram (a cada 30s).
        SetTimer(Some(main), HEARTBEAT, 2000, None);
    }
    with(App::tick);
}

pub fn dragging() -> bool { with(|a| a.cards.iter().any(|c| c.drag.is_some())).unwrap_or(true) }

/// Escala, tema claro e se há um app em tela cheia.
pub fn look() -> Option<(f64, bool, bool)> { with(|a| (a.scale, a.light, a.fullscreen)) }

/// Esconde os cartões, para a versão nova assumir o lugar.
pub fn hide_all() { notice::hide(); with(|a| { a.hide_details(); for c in &a.cards { unsafe { let _ = ShowWindow(c.hwnd, SW_HIDE); } } }); }

pub fn show_all() { with(|a| for c in &mut a.cards { c.visible = false; }); refresh(); }

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    taskbar::nudge();
    with(App::place_all);
}

fn hint() -> &'static str {
    let s = settings::get().clone();
    if !draw::LOGOS.iter().any(|(n, _)| s.shows(n)) { "Nenhuma IA selecionada" }
    else if s.shows("Claude") && !claude::connected() { "Clique direito para conectar" }
    else { "Aguardando dados…" }
}

impl App {
    fn theme(&self) -> Theme { Theme { light: self.light, advanced: settings::get().advanced } }

    fn tick(&mut self) {
        if self.cards.iter().any(|c| c.drag.is_some()) { return; }
        self.light = native::is_light(w!("SystemUsesLightTheme"));
        let s = settings::get().clone();
        let usage: Vec<_> = usage::read_all().into_iter().filter(|u| s.shows(&u.name)).collect();
        let wanted: Vec<(String, Vec<Usage>)> = if s.separate && !usage.is_empty() {
            usage.into_iter().map(|u| (u.name.clone(), vec![u])).collect()
        } else { vec![("*".into(), usage)] };

        let mut old = std::mem::take(&mut self.cards);
        for (key, usage) in wanted {
            let mut card = match old.iter().position(|c| c.key == key) {
                Some(i) => old.remove(i),
                None => Card {
                    hwnd: overlay(w!("AiBar.Card"), &format!("AiBar {key}"), WINDOW_EX_STYLE(0)), key, usage: vec![], drawn: String::new(), width: 0, height: 0,
                    target: 0, at: 0.0, placed: false, visible: false, hover: false, drag: None, moved: false,
                },
            };
            card.usage = usage;
            self.cards.push(card);
        }
        for gone in old {
            if gone.hover { self.hide_details(); }
            unsafe { let _ = DestroyWindow(gone.hwnd); }
        }
        self.arrange();
        self.place_all();
        if let Some(i) = self.cards.iter().position(|c| c.hover) { if self.popup_open() { self.show_details(i); } }
    }

    // ---------- posição ----------

    fn arrange(&mut self) {
        let (mon, _) = native::primary();
        let bar = native::taskbar(&mon);
        let buttons = if bar.is_some() { taskbar::now() } else { Default::default() };
        // Sem a medida dos ícones a posição sairia errada: espera um pouco.
        if bar.is_some() && buttons.icons.is_empty() && self.started.elapsed() < Duration::from_secs(10) { return; }
        if let Some(b) = &bar { self.scale = b.scale; }
        self.zones = layout::measure(&buttons.icons, &buttons.others, mon.left, bar.as_ref().map_or(mon.right, |b| b.right));
        let z = self.zones;
        // Só troca de lado sozinho se a diferença compensar, para não ficar pulando.
        if (z.left_room() - z.right_room()).abs() > 60 { self.widest_is_left = z.left_room() > z.right_room(); }

        let s = settings::get().clone();
        let hint = hint();
        let has = |list: &[String], i: usize| list.contains(&self.cards[i].key);
        let (mut left, mut right): (Vec<usize>, Vec<usize>) = (0..self.cards.len()).partition(|&i| match s.position {
            CLOCK => false,
            MANUAL if has(&s.left_of_icons, i) => true,
            MANUAL if has(&s.right_of_icons, i) => false,
            _ => self.widest_is_left,
        });
        if s.position == MANUAL {
            let rank = |list: &[String], i: usize| list.iter().position(|k| *k == self.cards[i].key).map_or(-1, |p| p as i32);
            left.sort_by_key(|&i| rank(&s.left_of_icons, i));
            right.sort_by_key(|&i| rank(&s.right_of_icons, i));
        }
        // Lado cheio: o cartão mais distante dos ícones passa para o outro, se lá couber.
        let min: Vec<i32> = self.cards.iter().map(|c| (self.width(c, hint, 2, 0.0) * self.scale).ceil() as i32 + PAD).collect();
        let fits = |room: i32, side: &[usize], extra: i32| side.iter().map(|&i| min[i]).sum::<i32>() + extra + PAD <= room;
        while !left.is_empty() && !fits(z.left_room(), &left, 0) && fits(z.right_room(), &right, min[left[0]]) { right.insert(0, left.remove(0)); }
        while let Some(&last) = right.last() {
            if fits(z.right_room(), &right, 0) || !fits(z.left_room(), &left, min[last]) { break; }
            left.push(last);
            right.pop();
        }
        self.apply(&left, z.left_room(), hint, |w| layout::stack_left_of(z.icons.left, w));
        self.apply(&right, z.right_room(), hint, |w| if s.position == CLOCK { layout::stack_left_of(z.free_right, w) } else { layout::stack_right_of(z.icons.right, w) });
    }

    fn width(&self, c: &Card, hint: &str, level: usize, stretch: f64) -> f64 {
        views::card_width(&c.usage, hint, level, stretch, self.ruler.canvas.as_ref().unwrap())
    }

    fn apply(&mut self, side: &[usize], room: i32, hint: &str, stack: impl Fn(&[i32]) -> Vec<i32>) {
        let each = layout::room_each(room, side.len()) as f64 / self.scale;
        let mut sizes = vec![];
        for &i in side {
            let c = &self.cards[i];
            let count = c.usage.len().max(1) as f64;
            let (level, stretch) = self.fit(c, hint, each.min(MAX_WIDTH * count));
            let dip = self.width(c, hint, level, stretch);
            sizes.push((dip * self.scale).round() as i32);
            if c.drag.is_none() { self.draw(i, hint, level, stretch, dip); }
        }
        for (&i, right) in side.iter().zip(stack(&sizes)) {
            let main = self.main;
            let c = &mut self.cards[i];
            if c.drag.is_some() { continue; }
            if c.go(right) { unsafe { SetTimer(Some(main), SLIDE, 15, None); } }
        }
    }

    /// A versão mais completa que cabe; o que sobrar alonga as barras de avanço.
    fn fit(&self, c: &Card, hint: &str, room: f64) -> (usize, f64) {
        let left = |level| room - self.width(c, hint, level, 0.0);
        let level = (0..2).find(|&l| left(l) >= 0.0).unwrap_or(2);
        // Em passos de 4, para não redesenhar a cada pequena variação.
        (level, ((left(level) / c.usage.len().max(1) as f64 / 4.0).floor() * 4.0).clamp(0.0, MAX_STRETCH))
    }

    /// Redesenha só se algo visível mudou.
    fn draw(&mut self, i: usize, hint: &str, level: usize, stretch: f64, dip: f64) {
        let theme = self.theme();
        let c = &mut self.cards[i];
        let shown: Vec<_> = c.usage.iter().map(|u| (&u.name, &u.color, u.limits.iter().map(|l| (&l.label, l.percent(), l.current())).collect::<Vec<_>>())).collect();
        let key = format!("{}{}{}{level}/{stretch}/{dip}/{}{:?}{}", theme.light, theme.advanced, c.hover, self.scale, shown, if c.usage.is_empty() { hint } else { "" });
        if key == c.drawn { return; }
        let (w, h) = ((dip * self.scale).round() as i32, (views::CARD_H * self.scale).round() as i32);
        let Some(layer) = Layer::new(w, h, self.scale) else { return };
        views::card(layer.canvas.as_ref().unwrap(), &theme, &c.usage, hint, level, stretch, dip, c.hover);
        (c.width, c.height, c.drawn) = (w, h, key);
        if !c.placed { c.at = 0.0; }
        let (x, y) = c.origin();
        layer.present(c.hwnd, x, y);
    }

    fn place_all(&mut self) {
        self.fullscreen = native::fullscreen_app(&native::primary().0);
        if self.fullscreen { self.hide_details(); }
        for c in &mut self.cards {
            let show = !self.fullscreen && c.placed;
            if show && c.drag.is_none() { c.place(); }
            if show != c.visible {
                c.visible = show;
                unsafe { let _ = ShowWindow(c.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
            }
        }
    }

    fn slide(&mut self) {
        let mut moving = false;
        for c in &mut self.cards {
            let left = c.target as f64 - c.at;
            if c.drag.is_some() || left == 0.0 { continue; }
            if left.abs() < 1.0 { c.at = c.target as f64; } else { c.at += left * 0.25; moving = true; }
            c.place();
        }
        if !moving { unsafe { let _ = KillTimer(Some(self.main), SLIDE); } }
    }

    /// Lado e ordem de cada cartão conforme onde estão na tela agora. Verdadeiro se mudou.
    fn read_order(&self) -> bool {
        let mut cards: Vec<_> = self.cards.iter().collect();
        cards.sort_by_key(|c| c.center());
        let mut s = settings::get();
        let side = |left: bool, old: &[String]| -> Vec<String> {
            cards.iter().filter(|c| (c.center() < self.zones.middle()) == left).map(|c| c.key.clone())
                // IAs ocultas (ou o cartão "juntas") mantêm o lugar que tinham.
                .chain(old.iter().filter(|k| !cards.iter().any(|c| c.key == **k)).cloned()).collect()
        };
        let (l, r) = (side(true, &s.left_of_icons), side(false, &s.right_of_icons));
        if s.position == MANUAL && l == s.left_of_icons && r == s.right_of_icons { return false; }
        (s.left_of_icons, s.right_of_icons, s.position) = (l, r, MANUAL);
        true
    }

    // ---------- detalhes ----------

    fn popup_open(&self) -> bool { unsafe { IsWindowVisible(self.popup) }.as_bool() }
    fn hide_details(&self) { unsafe { let _ = ShowWindow(self.popup, SW_HIDE); } }

    fn show_details(&self, i: usize) {
        let c = &self.cards[i];
        let theme = self.theme();
        let hint = if hint() == "Aguardando dados…" { "Os dados do Claude chegam após a próxima resposta no terminal; os do Antigravity, em alguns segundos." }
            else { "Clique com o botão direito e abra as Configurações." };
        let dip = views::details(self.ruler.canvas.as_ref().unwrap(), &theme, &c.usage, hint, None);
        let (w, h) = ((views::DETAILS_W * self.scale).round() as i32, (dip * self.scale).round() as i32);
        let Some(layer) = Layer::new(w, h, self.scale) else { return };
        views::details(layer.canvas.as_ref().unwrap(), &theme, &c.usage, hint, Some(dip));
        let ((x, y), (mon, _)) = (c.origin(), native::primary());
        layer.present(self.popup, x.clamp(mon.left, (mon.right - w).max(mon.left)), y - h - (8.0 * self.scale) as i32);
        unsafe {
            let _ = ShowWindow(self.popup, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(self.popup, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
        }
    }

    fn redraw(&mut self) { if !self.cards.iter().any(|c| c.drag.is_some()) { self.arrange(); } }

    // ---------- mouse ----------

    fn mouse_move(&mut self, i: usize) {
        if !self.cards[i].hover {
            self.cards[i].hover = true;
            unsafe { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.cards[i].hwnd, dwHoverTime: 0 }); }
            self.redraw();
            if self.cards[i].drag.is_none() { self.show_details(i); }
        }
        let Some((mouse, right)) = self.cards[i].drag else { return };
        let dx = native::cursor().x - mouse;
        if !self.cards[i].moved {
            if dx.abs() < 6 { return; } // um clique com leve tremor não conta
            self.cards[i].moved = true;
            self.hide_details();
        }
        self.cards[i].go(right + dx);
        self.cards[i].place();
        // Enquanto arrasta, os outros cartões abrem espaço.
        if self.read_order() { self.arrange(); settings_window::sync(); }
    }

    /// Ao soltar, o cartão é puxado para junto dos ícones.
    fn drop_card(&mut self, i: usize) {
        if self.cards[i].drag.take().is_none() || !self.cards[i].moved { return; }
        let s = settings::get().clone();
        s.save();
        self.tick();
    }
}

fn menu() {
    let Some(main) = with(|a| { a.hide_details(); a.main }) else { return };
    let p = native::cursor();
    let top = native::taskbar(&native::primary().0).map_or(p.y, |b| b.rect.top);
    let choice = unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING, 1, w!("Configurações…"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, MF_STRING, 2, w!("Sair"));
        let _ = SetForegroundWindow(main); // sem foco, o menu não fecharia ao clicar fora
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, p.x, top, None, main, None);
        let _ = DestroyMenu(m);
        r.0
    };
    match choice { 1 => settings_window::open(), 2 => unsafe { PostQuitMessage(0) }, _ => {} }
}

unsafe extern "system" fn card_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let on = |f: &dyn Fn(&mut App, usize)| { with(|a| if let Some(i) = a.cards.iter().position(|c| c.hwnd == h) { f(a, i) }); LRESULT(0) };
    match msg {
        WM_MOUSEMOVE => on(&|a, i| a.mouse_move(i)),
        WM_MOUSELEAVE => on(&|a, i| { a.cards[i].hover = false; a.hide_details(); a.redraw(); }),
        WM_LBUTTONDOWN => {
            on(&|a, i| { let c = &mut a.cards[i]; c.moved = false; c.drag = Some((native::cursor().x, c.at as i32)); });
            SetCapture(h);
            LRESULT(0)
        }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); LRESULT(0) }
        WM_CAPTURECHANGED => on(&|a, i| a.drop_card(i)),
        WM_RBUTTONUP => { menu(); LRESULT(0) }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

unsafe extern "system" fn main_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp.0 == SLIDE => { with(App::slide); }
        WM_TIMER => {
            let slow = with(|a| { a.beats += 1; if a.beats % 15 == 0 { a.tick(); true } else { a.place_all(); false } });
            if slow == Some(true) { update::apply_if_ready(); }
            notice::refresh();
        }
        WM_REFRESH => { PENDING.store(false, SeqCst); with(App::tick); }
        WM_UPDATE_STATUS => { settings_window::sync(); notice::refresh(); }
        WM_UPDATE_READY => { notice::refresh(); update::apply_if_ready(); }
        // Tema, escala, resolução ou Explorer reiniciado.
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE => { taskbar::nudge(); refresh(); return DefWindowProcW(h, msg, wp, lp); }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}
