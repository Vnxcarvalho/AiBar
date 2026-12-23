//! Atualização automática: baixa o AiBar.exe da última release do GitHub, confere e troca o arquivo no mesmo lugar.
use crate::{app, native, settings, settings_window, usage};
use serde_json::Value;
use std::{ffi::OsString, fs, os::windows::{io::AsRawHandle, process::CommandExt}, path::{Path, PathBuf}, process::{Child, Command, Stdio},
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, Mutex, OnceLock}, thread::{self, Thread}, time::{Duration, Instant}};
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{Foundation::*, Networking::WinHttp::*, System::Threading::*}};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Endereços trocáveis só ao compilar (para testar a atualização); o app publicado usa sempre o GitHub.
const API: &str = match option_env!("AIBAR_TEST_API") { Some(u) => u, None => "https://api.github.com/repos/Vnxcarvalho/AiBar/releases/latest" };
const DOWNLOADS: &str = match option_env!("AIBAR_TEST_DOWNLOADS") { Some(u) => u, None => "https://github.com/Vnxcarvalho/AiBar/releases/download/" };
const EVERY: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(10 * 60); // sem internet, por exemplo logo ao ligar o computador
const NOTICE_TIME: Duration = Duration::from_secs(60); // o card fica visível antes de instalar sozinho
const MAX_SIZE: usize = 50 << 20;

static STATUS: Mutex<String> = Mutex::new(String::new());
static READY: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);
static WORKER: OnceLock<Thread> = OnceLock::new();
static ASKED: AtomicBool = AtomicBool::new(false);
/// A pessoa pediu: pode reiniciar mesmo com as configurações abertas.
static BY_USER: AtomicBool = AtomicBool::new(false);
static NOTICE: Mutex<Option<Notice>> = Mutex::new(None);
/// A partir de quando pode instalar sem a pessoa pedir.
static DUE: Mutex<Option<Instant>> = Mutex::new(None);

/// O que o card de versão nova mostra.
#[derive(Clone, Debug)]
pub struct Notice { pub version: String, pub busy: bool, pub error: Option<String> }

pub fn notice() -> Option<Notice> { NOTICE.lock().unwrap().clone() }

pub fn notice_text(n: &Notice) -> String {
    if let Some(e) = &n.error { e.clone() }
    else if n.busy { status() }
    else if settings::get().auto_update { format!("Você usa a {VERSION}. A nova será instalada sozinha em instantes.") }
    else { format!("Você usa a {VERSION}. O AiBar reinicia ao atualizar.") }
}

fn announce(version: &str) {
    *NOTICE.lock().unwrap() = Some(Notice { version: version.into(), busy: false, error: None });
    *DUE.lock().unwrap() = Some(Instant::now() + NOTICE_TIME);
    app::post(app::WM_UPDATE_READY);
}

/// Se o card estiver aberto, mostra o erro nele.
fn show_error(e: &str) { if let Some(n) = NOTICE.lock().unwrap().as_mut() { n.busy = false; n.error = Some(e.into()); } }

/// "Atualizar agora".
pub fn install() {
    if let Some(n) = NOTICE.lock().unwrap().as_mut() { n.busy = true; n.error = None; }
    if READY.lock().unwrap().is_some() { BY_USER.store(true, SeqCst); app::post(app::WM_UPDATE_READY); } else { check_now(); }
}

/// "Depois": avisa de novo na próxima consulta.
pub fn postpone() {
    *NOTICE.lock().unwrap() = None;
    *DUE.lock().unwrap() = Some(Instant::now() + EVERY + NOTICE_TIME);
}

pub fn status() -> String {
    let s = STATUS.lock().unwrap();
    if s.is_empty() { format!("Versão {VERSION}") } else { s.clone() }
}

fn say(text: String) { *STATUS.lock().unwrap() = text; app::post(app::WM_UPDATE_STATUS); }

pub fn check_now() { ASKED.store(true, SeqCst); BY_USER.store(true, SeqCst); if let Some(t) = WORKER.get() { t.unpark(); } }

fn sibling(ending: &str) -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let mut name = exe.file_stem().map(OsString::from).unwrap_or_default();
    name.push(ending);
    Ok(exe.with_file_name(name))
}

/// Versão que não abriu depois de instalada: não tenta de novo sozinho.
fn failed_file() -> PathBuf { usage::root().join("atualizacao-falhou.txt") }

pub fn start() {
    let t = thread::Builder::new().stack_size(256 * 1024).spawn(|| {
        let mut wait = Duration::from_secs(if option_env!("AIBAR_TEST_API").is_some() { 3 } else { 30 });
        loop {
            let until = Instant::now() + wait;
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                if ASKED.load(SeqCst) { break; }
                thread::park_timeout(left);
            }
            wait = EVERY;
            if let Ok(old) = sibling(".old.exe") { let _ = fs::remove_file(old); } // sobra da última troca
            let asked = ASKED.swap(false, SeqCst);
            let waiting = READY.lock().unwrap().as_ref().map(|r| r.0.clone());
            if let Some(version) = waiting { if asked { app::post(app::WM_UPDATE_READY); } else { announce(&version); } continue; }
            if asked { say("Procurando…".into()); } else { BY_USER.store(false, SeqCst); }
            // Sem a atualização automática, só avisa: nada é baixado até a pessoa pedir.
            let found = check(asked).and_then(|r| match r {
                Some(r) if asked || settings::get().auto_update => { let v = r.version.clone(); fetch(r).map(|file| Some((v, Some(file)))) }
                r => Ok(r.map(|r| (r.version, None))),
            });
            match found {
                Ok(None) => { *NOTICE.lock().unwrap() = None; say(if asked { format!("Versão {VERSION}: é a mais nova") } else { String::new() }); }
                Ok(Some((version, file))) => {
                    say(format!("Versão {version} {}", if asked { "pronta: reiniciando…" } else if file.is_some() { "pronta para instalar" } else { "disponível" }));
                    if let Some(file) = file { *READY.lock().unwrap() = Some((version.clone(), file)); }
                    if asked { app::post(app::WM_UPDATE_READY); } else { announce(&version); }
                }
                Err(e) => {
                    wait = RETRY;
                    native::log(&format!("atualização: {e}"));
                    if asked { show_error(&e); }
                    say(if asked { e } else { String::new() });
                }
            }
        }
    });
    if let Ok(t) = t { let _ = WORKER.set(t.thread().clone()); }
}

/// "v2.10.1" -> (2, 10, 1)
fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let mut p = v.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok());
    let r = (p.next()??, p.next()??, p.next()??);
    p.next().is_none().then_some(r)
}

struct Release { version: String, url: String, sha256: String }

/// Lê a resposta do GitHub; `None` se não houver nada mais novo que `current`.
fn newer(json: &str, current: &str) -> Result<Option<Release>, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "Resposta inesperada do GitHub")?;
    let version = v.get("tag_name").and_then(Value::as_str).ok_or("Resposta inesperada do GitHub")?.trim_start_matches('v').to_string();
    if parse(&version).ok_or("Versão em formato desconhecido")? <= parse(current).unwrap_or_default() { return Ok(None); }
    let asset = v.get("assets").and_then(Value::as_array).into_iter().flatten()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("AiBar.exe")).ok_or("A versão nova não tem o AiBar.exe")?;
    let field = |k: &str| asset.get(k).and_then(Value::as_str).unwrap_or_default();
    let url = field("browser_download_url").to_string();
    if !url.starts_with(DOWNLOADS) { return Err("Endereço de download inesperado".into()); }
    let sha256 = field("digest").strip_prefix("sha256:").filter(|s| s.len() == 64).ok_or("A versão nova veio sem o código de conferência")?.to_lowercase();
    Ok(Some(Release { version, url, sha256 }))
}

fn check(asked: bool) -> Result<Option<Release>, String> {
    let json = get(API, 4 << 20)?;
    let Some(r) = newer(&String::from_utf8_lossy(&json), VERSION)? else { return Ok(None) };
    if !asked && fs::read_to_string(failed_file()).is_ok_and(|f| f.trim() == r.version) { return Ok(None); }
    Ok(Some(r))
}

/// Baixa e confere; devolve o arquivo pronto para a troca.
fn fetch(r: Release) -> Result<PathBuf, String> {
    say(format!("Baixando a versão {}…", r.version));
    let data = get(&r.url, MAX_SIZE)?;
    if native::sha256(&data).as_deref() != Some(&r.sha256) { return Err("O arquivo baixado não confere; nada foi alterado".into()); }
    let file = sibling(".new.exe").map_err(|e| e.to_string())?;
    fs::write(&file, &data).map_err(|e| format!("Sem permissão para atualizar nesta pasta ({e})"))?;
    // Antes de trocar, confirma que o arquivo novo roda neste computador.
    if let Err(e) = runs_as(&file, &r.version) { let _ = fs::remove_file(&file); return Err(e); }
    Ok(file)
}

fn runs_as(file: &Path, version: &str) -> Result<(), String> {
    let fail = |e: String| format!("A versão nova não abriu ({e}); nada foi alterado");
    let mut child = Command::new(file).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| fail(e.to_string()))?;
    let end = Instant::now() + Duration::from_secs(20);
    while child.try_wait().map_err(|e| fail(e.to_string()))?.is_none() {
        if Instant::now() > end { let _ = child.kill(); return Err(fail("demorou demais".into())); }
        thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().map_err(|e| fail(e.to_string()))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if said == version { Ok(()) } else { Err(fail(format!("disse ser \"{said}\""))) }
}

// ---------- troca ----------

/// Fechar as configurações é uma boa hora para instalar o que estava esperando.
pub fn apply_if_ready_later() { if READY.lock().unwrap().is_some() { app::post(app::WM_UPDATE_READY); } }

/// Instala a versão baixada e reinicia. Espera se a pessoa estiver arrastando um cartão ou mexendo nas configurações.
pub fn apply_if_ready() {
    let open = settings_window::window().is_some();
    if READY.lock().unwrap().is_none() || app::dragging() { return; }
    let early = || DUE.lock().unwrap().is_some_and(|d| Instant::now() < d);
    if !BY_USER.load(SeqCst) && (open || early() || !settings::get().auto_update) { return; }
    let Some((version, new)) = READY.lock().unwrap().take() else { return };
    if let Err(e) = swap(&version, &new, open) {
        native::log(&format!("atualização para {version}: {e}"));
        let _ = fs::write(failed_file(), &version);
        let _ = fs::remove_file(&new);
        show_error(&e);
        say(format!("Não foi possível atualizar: {e}"));
        app::refresh();
    }
}

fn swap(version: &str, new: &Path, reopen_settings: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = sibling(".old.exe").map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&old);
    // O Windows deixa renomear um programa aberto; o caminho final continua o mesmo.
    fs::rename(&exe, &old).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(new, &exe) { let _ = fs::rename(&old, &exe); return Err(e.to_string()); }

    app::hide_all();
    crate::release_single_instance();
    let ready = unsafe { CreateEventW(None, true, false, w!("AiBar.Updated")) }.ok();
    let mut cmd = Command::new(&exe);
    cmd.arg("--updated");
    if !reopen_settings { cmd.arg("--startup"); }
    let started = cmd.creation_flags(0x0800_0000).spawn();
    if let (Ok(child), Some(ready)) = (&started, ready) {
        if opened(child, ready) { let _ = fs::remove_file(failed_file()); std::process::exit(0); }
    }
    // Não abriu: volta para a versão que funcionava.
    if let Ok(mut child) = started { let _ = child.kill(); let _ = child.wait(); }
    let _ = fs::rename(&exe, new);
    fs::rename(&old, &exe).map_err(|e| format!("não consegui restaurar a versão anterior: {e}"))?;
    crate::take_single_instance();
    app::show_all();
    Err(format!("a versão {version} não abriu; mantive a {VERSION}"))
}

fn opened(child: &Child, ready: HANDLE) -> bool {
    unsafe { WaitForMultipleObjects(&[ready, HANDLE(child.as_raw_handle())], false, 20_000) == WAIT_OBJECT_0 }
}

/// Chamado pela versão nova quando já está na tela.
pub fn tell_opened() {
    unsafe { if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, w!("AiBar.Updated")) { let _ = SetEvent(e); let _ = CloseHandle(e); } }
}

// ---------- rede (WinHTTP, do próprio Windows) ----------

struct Http(*mut core::ffi::c_void);
impl Http {
    fn ok(p: *mut core::ffi::c_void) -> Result<Self, String> { if p.is_null() { Err(net(windows::core::Error::from_thread())) } else { Ok(Self(p)) } }
}
impl Drop for Http { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }

fn net(e: windows::core::Error) -> String { format!("Sem conexão com o GitHub (erro {})", e.code().0 & 0xFFFF) }

fn get(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let (secure, rest) = match url.strip_prefix("https://") { Some(r) => (true, r), None => (false, url.strip_prefix("http://").ok_or("endereço inválido")?) };
    let (host, path) = rest.split_once('/').ok_or("endereço inválido")?;
    let (host, port) = match host.split_once(':') { Some((h, p)) => (h, p.parse().map_err(|_| "endereço inválido")?), None => (host, if secure { 443 } else { 80 }) };
    unsafe {
        let session = Http::ok(WinHttpOpen(w!("AiBar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let conn = Http::ok(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let req = Http::ok(WinHttpOpenRequest(conn.0, w!("GET"), &HSTRING::from(format!("/{path}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(net)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(net)?;
        let (mut code, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&mut code as *mut u32).cast()), &mut size, std::ptr::null_mut()).map_err(net)?;
        if code != 200 { return Err(format!("O GitHub respondeu com erro {code}")); }
        let (mut out, mut buf) = (Vec::new(), vec![0u8; 64 * 1024]);
        loop {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n).map_err(net)?;
            if n == 0 { return Ok(out); }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max { return Err("Arquivo grande demais".into()); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, url: &str, digest: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"x.zip"}},{{"name":"AiBar.exe","browser_download_url":"{url}","digest":"{digest}"}}]}}"#)
    }
    #[test]
    fn compara_versoes_por_numero() {
        assert!(parse("v2.10.0") > parse("2.9.9"));
        assert_eq!((parse("2.0"), parse("2.0.0-beta"), parse("1.2.3.4")), (None, None, None));
    }
    #[test]
    fn so_aceita_release_confiavel() {
        let (url, sha) = (format!("{DOWNLOADS}v2.0.1/AiBar.exe"), format!("sha256:{}", "a".repeat(64)));
        assert_eq!(newer(&release("v2.0.1", &url, &sha), "2.0.0").unwrap().unwrap().version, "2.0.1");
        assert!(newer(&release("v2.0.0", &url, &sha), "2.0.0").unwrap().is_none());
        assert!(newer(&release("v1.0.0", &url, &sha), "2.0.0").unwrap().is_none());
        assert!(newer(&release("v2.0.1", "https://exemplo.com/AiBar.exe", &sha), "2.0.0").is_err());
        assert!(newer(&release("v2.0.1", &url, ""), "2.0.0").is_err());
        assert!(newer("<html>", "2.0.0").is_err());
    }
    #[test]
    fn sha256_do_windows() { assert_eq!(native::sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"); }
}
