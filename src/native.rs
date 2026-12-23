//! Pequenas funções sobre a API do Windows.
use crate::usage;
use std::{ffi::c_void, fs, io::Write, os::windows::io::AsRawHandle, process::Child};
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{
    Foundation::*, Graphics::Gdi::*, Security::Cryptography::*, System::{JobObjects::*, Registry::*, Threading::*, Time::*},
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
}};

/// Anota um erro em erro.txt, na pasta de dados.
pub fn log(text: &str) {
    let file = usage::root().join("erro.txt");
    if fs::metadata(&file).is_ok_and(|m| m.len() > 100_000) { let _ = fs::remove_file(&file); }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{} v{} {text}", local_time(usage::now()).full(), env!("CARGO_PKG_VERSION"));
    }
}

// ---------- registro ----------

pub fn reg_string(key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

/// Grava o valor, ou apaga se for `None`.
pub fn reg_set_string(key: &str, name: &str, value: Option<&str>) -> Result<(), String> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let r = unsafe {
        match value {
            Some(v) => {
                let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name),
        }
    };
    if r == ERROR_SUCCESS || (value.is_none() && r == ERROR_FILE_NOT_FOUND) { Ok(()) } else { Err(windows::core::Error::from(r.to_hresult()).message()) }
}

/// Tema claro? `SystemUsesLightTheme` vale para a barra; `AppsUseLightTheme`, para janelas.
pub fn is_light(name: PCWSTR) -> bool {
    let (mut v, mut size) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), name,
            RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut size))
    };
    r == ERROR_SUCCESS && v == 1
}

// ---------- processos ----------

/// Mutex do Windows com nome, solto ao sair do escopo.
pub struct NamedMutex(HANDLE);
impl NamedMutex {
    pub fn lock(name: &str, ms: u32) -> Option<Self> {
        unsafe {
            let h = CreateMutexW(None, false, &HSTRING::from(name)).ok()?;
            let r = WaitForSingleObject(h, ms);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED { Some(Self(h)) } else { let _ = CloseHandle(h); None }
        }
    }
}
impl Drop for NamedMutex {
    fn drop(&mut self) { unsafe { let _ = ReleaseMutex(self.0); let _ = CloseHandle(self.0); } }
}

/// Agrupa um processo e os filhos dele, para poder encerrar todos juntos.
pub struct Job(Option<HANDLE>);
impl Job {
    pub fn with(child: &Child) -> Self {
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok();
            if let Some(j) = job { let _ = AssignProcessToJobObject(j, HANDLE(child.as_raw_handle())); }
            Self(job)
        }
    }
    pub fn kill(&self) { if let Some(j) = self.0 { unsafe { let _ = TerminateJobObject(j, 1); } } }
}
impl Drop for Job {
    fn drop(&mut self) { if let Some(j) = self.0 { unsafe { let _ = CloseHandle(j); } } }
}

pub fn sha256(data: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.is_ok();
    ok.then(|| hash.iter().map(|b| format!("{b:02x}")).collect())
}

// ---------- hora local ----------

#[derive(PartialEq, Clone, Copy)]
pub struct Local { pub year: u16, pub month: u16, pub day: u16, pub hour: u16, pub minute: u16 }
impl Local {
    pub fn full(&self) -> String { format!("{:02}/{:02}/{} {:02}:{:02}", self.day, self.month, self.year, self.hour, self.minute) }
    pub fn same_day(&self, o: &Local) -> bool { (self.year, self.month, self.day) == (o.year, o.month, o.day) }
}

pub fn local_time(unix: i64) -> Local {
    let t = ((unix + 11_644_473_600) * 10_000_000) as u64;
    let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut utc, mut l) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        if SystemTimeToTzSpecificLocalTime(None, &utc, &mut l).is_err() { l = utc; }
    }
    Local { year: l.wYear, month: l.wMonth, day: l.wDay, hour: l.wHour, minute: l.wMinute }
}

// ---------- telas e janelas ----------

/// Limites e área útil do monitor principal.
pub fn primary() -> (RECT, RECT) {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut i); }
    (i.rcMonitor, i.rcWork)
}

pub fn window_rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.is_ok().then_some(r)
}

pub fn taskbar_window() -> Option<HWND> { unsafe { FindWindowExW(None, None, w!("Shell_TrayWnd"), PCWSTR::null()) }.ok().filter(|h| !h.is_invalid()) }

pub struct Taskbar { pub rect: RECT, /** Início da área do relógio. */ pub right: i32, pub scale: f64 }

/// A barra de tarefas, se estiver visível embaixo.
pub fn taskbar(mon: &RECT) -> Option<Taskbar> {
    unsafe {
        let hwnd = taskbar_window()?;
        let b = window_rect(hwnd)?;
        if !IsWindowVisible(hwnd).as_bool() || b.right - b.left <= b.bottom - b.top || b.top >= mon.bottom - 10 { return None; }
        let tray = FindWindowExW(Some(hwnd), None, w!("TrayNotifyWnd"), PCWSTR::null()).ok().and_then(window_rect).filter(|t| t.left > b.left);
        Some(Taskbar { rect: b, right: tray.map_or(mon.right, |t| t.left), scale: GetDpiForWindow(hwnd).max(96) as f64 / 96.0 })
    }
}

/// Há um app em tela cheia (vídeo, jogo) no monitor principal?
pub fn fullscreen_app(mon: &RECT) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() || !IsWindowVisible(h).as_bool() { return false; }
        let Some(r) = window_rect(h) else { return false };
        if r.left > mon.left || r.top > mon.top || r.right < mon.right || r.bottom < mon.bottom { return false; }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(h, &mut cls) as usize;
        // Área de trabalho e telas do próprio Windows (Iniciar, Alt+Tab) também ocupam o monitor todo.
        !matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow")
    }
}

pub fn cursor() -> POINT { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } p }

pub fn warn(owner: Option<HWND>, text: &str) {
    unsafe { MessageBoxW(owner, &HSTRING::from(text), w!("AiBar"), MB_OK | MB_ICONWARNING); }
}

/// Escurece ou clareia a barra de título.
pub fn dark_title(h: HWND, dark: bool) {
    use windows::Win32::Graphics::Dwm::*;
    let v = dark as i32;
    unsafe { let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&v as *const i32).cast::<c_void>(), 4); }
}
