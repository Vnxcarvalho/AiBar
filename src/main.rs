//! AiBar: uso dos limites das IAs sobre a barra de tarefas do Windows.
#![windows_subsystem = "windows"]

mod antigravity;
mod app;
mod claude;
mod draw;
mod layout;
mod native;
mod notice;
mod settings;
mod settings_window;
mod taskbar;
mod update;
mod usage;
mod views;

use std::{fs, io::Write, os::windows::ffi::OsStrExt, sync::{atomic::{AtomicIsize, Ordering::SeqCst}, OnceLock}, thread::{self, Thread}};
use windows::{core::{w, PCWSTR}, Win32::{Foundation::*, Storage::FileSystem::*, System::{Com::*, Threading::*}, UI::WindowsAndMessaging::*}};

static SINGLE: AtomicIsize = AtomicIsize::new(0);
static ANTIGRAVITY: OnceLock<Thread> = OnceLock::new();

/// Falso se o AiBar já estiver aberto.
pub fn take_single_instance() -> bool {
    unsafe {
        let Ok(h) = CreateMutexW(None, true, w!("AiBar.SingleInstance")) else { return true };
        if GetLastError() == ERROR_ALREADY_EXISTS { let _ = CloseHandle(h); return false; }
        SINGLE.store(h.0 as isize, SeqCst);
        true
    }
}

pub fn release_single_instance() {
    let h = SINGLE.swap(0, SeqCst);
    if h != 0 { unsafe { let _ = CloseHandle(HANDLE(h as _)); } }
}

/// As preferências mudaram: reavalia já se o Antigravity deve ser consultado.
pub fn wake_pollers() { if let Some(t) = ANTIGRAVITY.get() { t.unpark(); } }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    std::panic::set_hook(Box::new(|p| native::log(&format!("parou: {p}"))));

    if has("--version") { let _ = writeln!(std::io::stdout(), "{}", update::VERSION); return; }
    // Chamado pelo Claude Code (status line): recebe JSON no stdin, grava os limites e sai.
    if has("--capture") { std::process::exit(claude::capture()); }
    if has("--connect") || has("--disconnect") {
        if let Err(e) = if has("--connect") { claude::connect() } else { claude::disconnect() } { native::warn(None, &e); std::process::exit(1); }
        return;
    }

    let open = unsafe { CreateEventW(None, false, false, w!("AiBar.OpenSettings")) }.unwrap_or_default();
    // Já está aberto: só pede para a outra instância mostrar as configurações.
    if !take_single_instance() { if !has("--startup") { unsafe { let _ = SetEvent(open); } } return; }

    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    let _ = fs::create_dir_all(usage::usage_dir());
    draw::start();
    taskbar::watch();
    if let Ok(t) = thread::Builder::new().stack_size(256 * 1024).spawn(antigravity::poll) { let _ = ANTIGRAVITY.set(t.thread().clone()); }
    app::start();
    update::start();
    if has("--updated") { update::tell_opened(); }
    if !has("--startup") { settings_window::open(); }
    run(open);
}

fn run(open: HANDLE) {
    // Dados novos chegam pelo aviso do sistema de arquivos, sem reler os arquivos a toda hora.
    let dir: Vec<u16> = usage::usage_dir().as_os_str().encode_wide().chain([0]).collect();
    let files = unsafe { FindFirstChangeNotificationW(PCWSTR(dir.as_ptr()), false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) };
    let mut handles = vec![open];
    handles.extend(files.ok());
    unsafe {
        loop {
            let r = MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE).0;
            match r {
                0 => settings_window::open(),
                1 if handles.len() == 2 => {
                    app::refresh();
                    if FindNextChangeNotification(handles[1]).is_err() { handles.truncate(1); }
                }
                _ => {}
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT { return; }
                if settings_window::window().is_some_and(|h| IsDialogMessageW(h, &m).as_bool()) { continue; }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
}
