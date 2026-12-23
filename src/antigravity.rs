//! Uso do Antigravity pela CLI oficial (`agy usage --json`, v1.5.22+). Não gasta cota.
use crate::{native, settings, usage::{self, Limit, Usage}};
use serde_json::Value;
use std::{fs, io::Read, os::windows::process::CommandExt, path::PathBuf, process::{Command, Stdio}, sync::mpsc, thread, time::{Duration, Instant}};

const EVERY: Duration = Duration::from_secs(5 * 60);
const MAX_WAIT: Duration = Duration::from_secs(40 * 60);

fn find_cli() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("agy").join("bin")))
        .map(|d| d.join("agy.exe")).find(|p| p.is_file())
}

/// Consulta a cada 5 minutos; se falhar, espera cada vez mais. `unpark` reavalia se a IA está visível.
pub fn poll() {
    let shown = || settings::get().shows("Antigravity");
    let mut wait = EVERY;
    loop {
        if !shown() { thread::park(); continue; }
        let mut ok = true;
        if let Some(cli) = find_cli() {
            if let Err(e) = query(&cli).and_then(|json| save(&json)) {
                ok = false; // mantém o último dado; o detalhe mostra há quanto tempo foi atualizado
                let _ = fs::write(usage::root().join("antigravity-erro.txt"), format!("{} {e}", native::local_time(usage::now()).full()));
            }
        }
        wait = if ok { EVERY } else { (wait * 2).min(MAX_WAIT) };
        let until = Instant::now() + wait;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            thread::park_timeout(left);
            if !shown() { break; }
        }
    }
}

fn query(cli: &PathBuf) -> Result<String, String> {
    let mut child = Command::new(cli).args(["usage", "--json"]).current_dir(usage::root())
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn().map_err(|e| e.to_string())?;
    let job = native::Job::with(&child);
    let (tx, rx) = mpsc::channel();
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    thread::spawn(move || {
        let errors = thread::spawn(move || { let mut s = Vec::new(); let _ = err.read_to_end(&mut s); s });
        let mut s = Vec::new();
        let _ = out.read_to_end(&mut s);
        let _ = tx.send((s, errors.join().unwrap_or_default()));
    });
    let Ok((out, err)) = rx.recv_timeout(Duration::from_secs(45)) else {
        job.kill();
        let _ = child.kill();
        let _ = child.wait();
        return Err("agy não respondeu em 45s".into());
    };
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() { return Err(format!("agy saiu com código {}: {}", status.code().unwrap_or(-1), String::from_utf8_lossy(&err))); }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn save(json: &str) -> Result<(), String> {
    let limits = parse(json)?;
    usage::write("antigravity.json", &Usage { name: "Antigravity".into(), color: "#4285F4".into(), updated_at: usage::now(), limits }).map_err(|e| e.to_string())
}

fn parse(json: &str) -> Result<Vec<Limit>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let groups = v.pointer("/command/data/groups").and_then(Value::as_array).ok_or("resposta do agy em formato desconhecido")?;
    let mut limits = Vec::new();
    for g in groups {
        let group = match g.get("name").and_then(Value::as_str) {
            Some("Gemini Models") => Some("Gemini"),
            Some("Claude and GPT models") => Some("Claude e GPT"),
            n => n,
        };
        let mut of_group: Vec<_> = g.get("buckets").and_then(Value::as_array).into_iter().flatten().filter_map(|b| {
            if b.get("disabled").and_then(Value::as_bool) == Some(true) { return None; }
            // Alguns planos informam só uma quantidade, que não dá para converter em porcentagem.
            let left = b.get("remaining_fraction")?.as_f64()?;
            let window = b.get("window").and_then(Value::as_str).unwrap_or("?");
            Some(Limit {
                label: if window == "weekly" { "7d" } else { window }.into(),
                used_percent: ((1.0 - left) * 1000.0).round() / 10.0,
                resets_at: b.get("reset_time").and_then(Value::as_str).and_then(parse_time).unwrap_or(0),
                group: group.map(Into::into),
            })
        }).collect();
        of_group.sort_by_key(|l| l.label == "7d"); // sessão antes da semana
        limits.append(&mut of_group);
    }
    if limits.is_empty() { Err("agy não informou nenhum limite em porcentagem".into()) } else { Ok(limits) }
}

/// ISO 8601 ("2026-12-23T12:00:00.5Z", "...-03:00") para segundos Unix.
fn parse_time(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let secs = n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    let zone = s.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first() {
        Some(sign @ (b'+' | b'-')) => {
            let v = zone.get(1..3)?.parse::<i64>().ok()? * 3600 + zone.get(zone.len() - 2..)?.parse::<i64>().ok()? * 60;
            if *sign == b'-' { -v } else { v }
        }
        _ => 0,
    };
    // Dias desde 1970 (calendário gregoriano, ano começando em março).
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + secs - offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn datas() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-23T12:00:00Z"), Some(1_798_027_200));
        assert_eq!(parse_time("2026-12-23T12:00:00.123456Z"), Some(1_798_027_200));
        assert_eq!(parse_time("2026-12-23T09:00:00-03:00"), Some(1_798_027_200));
        assert_eq!(parse_time("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(parse_time("ontem"), None);
    }
    #[test]
    fn grupos() {
        let l = parse(r#"{"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[
            {"window":"weekly","remaining_fraction":0.925,"reset_time":"2026-12-23T12:00:00Z"},
            {"window":"5h","remaining_fraction":1},{"window":"x","disabled":true,"remaining_fraction":0},{"window":"y"}]}]}}}"#).unwrap();
        assert_eq!(l.iter().map(|l| (l.label.as_str(), l.used_percent, l.resets_at)).collect::<Vec<_>>(), [("5h", 0.0, 0), ("7d", 7.5, 1_798_027_200)]);
        assert_eq!(l[0].group.as_deref(), Some("Gemini"));
        assert!(parse("{}").is_err());
    }
}
