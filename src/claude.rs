//! Uso do Claude, recebido pela status line oficial do Claude Code. Nenhum token é lido.
use crate::usage::{self, Limit, Usage};
use serde_json::{json, Map, Value};
use std::{fs, io::{Read, Write}, path::PathBuf};

const WINDOWS: [(&str, &str); 2] = [("five_hour", "5h"), ("seven_day", "7d")];

/// `--capture`: recebe o JSON do Claude Code no stdin, grava os limites e imprime um resumo.
pub fn capture() -> i32 {
    let mut text = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut text);
    let text = String::from_utf8_lossy(&text);
    let v: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(e) => { let _ = writeln!(std::io::stderr(), "{e}"); return 1; }
    };
    let mut limits = parse(&v);
    if !limits.is_empty() {
        match save(&limits) {
            Ok(l) => limits = l,
            Err(e) => { let _ = writeln!(std::io::stderr(), "{e}"); return 1; }
        }
    }
    // O que for impresso aqui aparece na status line do Claude Code.
    let line = limits.iter().map(|l| format!("{} {}", l.label, l.percent())).collect::<Vec<_>>().join("  ");
    let _ = std::io::stdout().write_all(line.as_bytes());
    0
}

fn parse(v: &Value) -> Vec<Limit> {
    WINDOWS.iter().filter_map(|(key, label)| {
        let w = v.get("rate_limits")?.get(key)?;
        Some(Limit {
            label: label.to_string(), used_percent: w.get("used_percentage")?.as_f64()?,
            resets_at: w.get("resets_at")?.as_f64()? as i64, group: None,
        })
    }).collect()
}

fn save(incoming: &[Limit]) -> std::io::Result<Vec<Limit>> {
    let _lock = crate::native::NamedMutex::lock("AiBar.ClaudeFile", 3000); // várias sessões podem gravar juntas
    let old = usage::read(&usage::usage_dir().join("claude.json")).map(|u| u.limits).unwrap_or_default();
    let merged: Vec<_> = WINDOWS.iter().filter_map(|(_, label)| {
        let find = |list: &[Limit]| list.iter().find(|l| l.label == *label).cloned();
        newest(find(&old), find(incoming))
    }).collect();
    usage::write("claude.json", &Usage { name: "Claude".into(), color: "#D97757".into(), updated_at: usage::now(), limits: merged.clone() })?;
    Ok(merged)
}

/// Uma sessão parada pode reenviar números antigos. Dentro do mesmo período o uso só cresce,
/// então vale o maior; entre períodos diferentes, vale o que termina depois.
fn newest(a: Option<Limit>, b: Option<Limit>) -> Option<Limit> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if (a.resets_at - b.resets_at).abs() > 600 {
            if a.resets_at > b.resets_at { a } else { b }
        } else if a.used_percent > b.used_percent { a } else { b }),
        (a, b) => a.or(b),
    }
}

// ---------- ligação com ~/.claude/settings.json ----------

fn file() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude")).join("settings.json")
}

fn load() -> Result<Map<String, Value>, String> {
    let file = file();
    if !file.exists() { return Ok(Map::new()); }
    let text = usage::read_text(&file).map_err(|e| e.to_string())?;
    match serde_json::from_str(&text) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err("O settings.json do Claude Code está inválido; não vou alterá-lo.".into()),
    }
}

fn is_ours(s: &Map<String, Value>) -> bool {
    s.get("statusLine").and_then(|l| l.get("command")).and_then(Value::as_str).is_some_and(|c| c.to_lowercase().contains("aibar.exe"))
}

pub fn connected() -> bool { load().is_ok_and(|s| is_ours(&s)) }

pub fn connect() -> Result<(), String> {
    let mut s = load()?;
    if s.get("statusLine").is_some_and(|l| !l.is_null()) && !is_ours(&s) {
        return Err("Você já tem uma status line configurada no Claude Code. Não vou sobrescrevê-la.".into());
    }
    // Barras normais: o Git Bash engole as invertidas.
    let mut exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string().replace('\\', "/");
    if exe.contains(' ') { exe = format!("\"{exe}\""); }
    s.insert("statusLine".into(), json!({ "type": "command", "command": format!("{exe} --capture") }));
    store(s)
}

pub fn disconnect() -> Result<(), String> {
    let mut s = load()?;
    if !is_ours(&s) { return Ok(()); }
    s.shift_remove("statusLine"); // mantém a ordem das outras chaves
    store(s)
}

fn store(s: Map<String, Value>) -> Result<(), String> {
    let file = file();
    if file.exists() { fs::copy(&file, file.with_file_name("settings.json.aibar-bak")).map_err(|e| e.to_string())?; }
    // Grava no próprio arquivo: trocar por outro desfaria um link simbólico.
    fs::write(&file, serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(used: f64, reset: i64) -> Option<Limit> { Some(Limit { label: "5h".into(), used_percent: used, resets_at: reset, group: None }) }

    #[test]
    fn mesmo_periodo_vale_o_maior() {
        assert_eq!(newest(l(40.0, 10_000), l(30.0, 10_100)), l(40.0, 10_000));
        assert_eq!(newest(l(40.0, 10_000), l(50.0, 10_000)), l(50.0, 10_000));
    }
    #[test]
    fn periodo_novo_vence() { assert_eq!(newest(l(90.0, 10_000), l(1.0, 28_000)), l(1.0, 28_000)); }
    #[test]
    fn le_so_o_que_veio() {
        let v = json!({ "rate_limits": { "five_hour": { "used_percentage": 42, "resets_at": 1.5e9 }, "seven_day": null } });
        assert_eq!(parse(&v), vec![l(42.0, 1_500_000_000).unwrap()]);
        assert!(parse(&json!({})).is_empty());
    }
}
