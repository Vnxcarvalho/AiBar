//! Preferências, gravadas em settings.json (mesmo formato da versão 1).
use crate::{native, usage};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const AUTO: u8 = 0; // lado dos ícones com mais espaço
pub const CLOCK: u8 = 1; // ao lado do relógio
pub const MANUAL: u8 = 2; // lado e ordem em que foram soltos

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub hidden: Vec<String>,
    pub separate: bool,
    /// Avançada: sessão e semana na barra. Simples: só a sessão.
    pub advanced: bool,
    pub position: u8,
    pub left_of_icons: Vec<String>,
    pub right_of_icons: Vec<String>,
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { hidden: vec![], separate: false, advanced: true, position: AUTO, left_of_icons: vec![], right_of_icons: vec![], auto_update: true }
    }
}

impl Settings {
    pub fn shows(&self, name: &str) -> bool { !self.hidden.iter().any(|h| h == name) }

    pub fn show(&mut self, name: &str, on: bool) {
        self.hidden.retain(|h| h != name);
        if !on { self.hidden.push(name.into()); }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            if let Err(e) = usage::write_atomic(&usage::root().join("settings.json"), &json) { native::log(&format!("settings.json: {e}")); }
        }
    }
}

/// Preferências atuais. Não segure o retorno enquanto chama outras partes do app.
pub fn get() -> MutexGuard<'static, Settings> {
    static CURRENT: OnceLock<Mutex<Settings>> = OnceLock::new();
    CURRENT.get_or_init(|| Mutex::new(usage::read_text(&usage::root().join("settings.json")).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())).lock().unwrap()
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn starts_with_windows() -> bool { native::reg_string(RUN_KEY, "AiBar").is_some() }

pub fn set_start_with_windows(on: bool) -> Result<(), String> {
    // --startup: abre só o cartão, sem a janela de configurações.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    native::reg_set_string(RUN_KEY, "AiBar", on.then(|| format!("\"{}\" --startup", exe.display())).as_deref())
}
