//! Dados de uso: cada .json em `usage_dir()` é uma IA na barra.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}, sync::OnceLock, time::{SystemTime, UNIX_EPOCH}};

/// Um limite (ex.: 5h). `resets_at` em segundos Unix; 0 = não informado.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    pub label: String,
    pub used_percent: f64,
    #[serde(default)]
    pub resets_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

impl Limit {
    pub fn expired(&self) -> bool { self.resets_at > 0 && now() >= self.resets_at }
    pub fn current(&self) -> f64 { if self.expired() { 0.0 } else { self.used_percent.clamp(0.0, 100.0) } }
    pub fn percent(&self) -> String { format!("{}%", self.current().round()) }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub updated_at: i64,
    pub limits: Vec<Limit>,
}

pub fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }

/// Pasta de dados: %LOCALAPPDATA%\AiBar (ou AIBAR_HOME, para testes).
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| match std::env::var_os("AIBAR_HOME") {
        Some(p) => p.into(),
        None => PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("AiBar"),
    })
}

pub fn usage_dir() -> PathBuf { root().join("usage") }

/// Lê um texto ignorando a marca BOM, que alguns editores do Windows gravam.
pub fn read_text(file: &Path) -> io::Result<String> {
    let s = fs::read_to_string(file)?;
    Ok(s.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(s))
}

pub fn read(file: &Path) -> Option<Usage> { serde_json::from_str(&read_text(file).ok()?).ok() }

pub fn read_all() -> Vec<Usage> {
    let mut files: Vec<_> = fs::read_dir(usage_dir()).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))).collect();
    files.sort();
    files.iter().filter_map(|f| read(f)).collect()
}

/// Grava em arquivo temporário e troca, para ninguém ler um arquivo pela metade.
pub fn write_atomic(file: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() { fs::create_dir_all(dir)?; }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, file)
}

pub fn write(name: &str, usage: &Usage) -> io::Result<()> {
    write_atomic(&usage_dir().join(name), &serde_json::to_string_pretty(usage)?)
}
