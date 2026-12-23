//! Desenho dos cartões e do painel de detalhes. Medidas em DIP.
use crate::{draw::{color, fade, logo, Align::*, Canvas, Font}, native, usage::{now, Limit, Usage}};

pub const CARD_H: f64 = 46.0;
pub const DETAILS_W: f64 = 288.0;
const HINT_FONT: Font = Font { size: 12.0, bold: false };

pub struct Theme { pub light: bool, pub advanced: bool }
impl Theme {
    fn text(&self, opacity: f64) -> u32 { fade(if self.light { 0x1B1B1B } else { 0xFFFFFF }, opacity) }
}

/// Medidas de cada nível: 0 = completo, 1 = compacto, 2 = mínimo, com a barra embaixo do número.
struct Level { gap: f64, icon: f64, margin: f64, label: f64, meter: f64, pct: f64 }
const LEVELS: [Level; 3] = [
    Level { gap: 16.0, icon: 32.0, margin: 9.0, label: 54.0, meter: 64.0, pct: 38.0 },
    Level { gap: 10.0, icon: 26.0, margin: 6.0, label: 19.0, meter: 30.0, pct: 34.0 },
    Level { gap: 10.0, icon: 26.0, margin: 6.0, label: 0.0, meter: 52.0, pct: 0.0 },
];

/// Com vários grupos (Antigravity), a barra mostra o mais usado de cada período.
fn lines(u: &Usage, advanced: bool) -> Vec<&Limit> {
    let mut out: Vec<&Limit> = vec![];
    for l in &u.limits {
        match out.iter_mut().find(|o| o.label == l.label) {
            Some(o) => if l.current() > o.current() { *o = l },
            None => out.push(l),
        }
    }
    out.truncate(if advanced { 2 } else { 1 });
    out
}

pub fn card_width(usage: &[Usage], hint: &str, level: usize, stretch: f64, measure: &Canvas) -> f64 {
    let v = &LEVELS[level];
    let inside = if usage.is_empty() { 17.0 + measure.measure(hint, HINT_FONT) + 2.0 } else {
        usage.iter().map(|u| v.icon + v.margin + if u.limits.is_empty() { 0.0 } else { v.label + v.meter + stretch + v.pct }).sum::<f64>()
            + v.gap * (usage.len() - 1) as f64
    };
    inside + 8.0 + 9.0 + 2.0
}

pub fn card(c: &Canvas, t: &Theme, usage: &[Usage], hint: &str, level: usize, stretch: f64, width: f64, hover: bool) {
    let back = match (t.light, hover) { (true, true) => 0xFFFFFFFF, (true, false) => 0xFFF3F3F3, (false, true) => 0xFF333333, (false, false) => 0xFF1F1F1F };
    c.round_rect(0.0, 0.0, width, CARD_H, 10.0, back, Some(if t.light { 0x2000_0000 } else { 0x28FF_FFFF }));
    let mut x = 9.0;
    if usage.is_empty() {
        c.round_rect(x, 18.0, 10.0, 10.0, 5.0, color("#D97757"), None);
        c.text(hint, x + 17.0, 0.0, width - x - 17.0, CARD_H, HINT_FONT, t.text(0.8), Left);
        return;
    }
    let v = &LEVELS[level];
    for (i, u) in usage.iter().enumerate() {
        // Risco entre as IAs, quando estão no mesmo cartão.
        if i > 0 { c.round_rect(x - v.gap / 2.0 - 0.5, 12.0, 1.0, CARD_H - 24.0, 0.0, t.text(0.16), None); }
        icon(c, u, x, (CARD_H - v.icon) / 2.0, v.icon);
        x += v.icon + v.margin;
        let list = lines(u, t.advanced);
        let each = if level == 2 { 21.0 } else { 19.0 };
        let mut y = (CARD_H - each * list.len() as f64) / 2.0;
        let meter = v.meter + stretch;
        for l in &list {
            let size = [12.5, 11.5, 11.0][level];
            let bold = Font { size, bold: true };
            if level == 2 {
                c.text(&l.label, x, y, meter, 15.0, Font { size, bold: false }, t.text(0.8), Left);
                c.text(&l.percent(), x, y, meter, 15.0, bold, t.text(1.0), Right);
                bar(c, t, l.current(), &u.color, x, y + 15.0, meter, 4.0);
            } else {
                let label = match l.label.as_str() { "5h" if level == 0 => "Sessão", "7d" if level == 0 => "Semana", s => s };
                c.text(label, x, y, v.label, each, Font { size, bold: false }, t.text(0.8), Left);
                bar(c, t, l.current(), &u.color, x + v.label, y + 7.0, meter, 5.0);
                c.text(&l.percent(), x + v.label + meter, y, v.pct, each, bold, t.text(1.0), Right);
            }
            y += each;
        }
        x += if u.limits.is_empty() { 0.0 } else { v.label + meter + v.pct } + v.gap;
    }
}

/// Logo oficial ou, para as demais IAs, um quadrado com a inicial.
fn icon(c: &Canvas, u: &Usage, x: f64, y: f64, size: f64) {
    if let Some(img) = logo(&u.name) { return c.image(img, x, y, size); }
    c.round_rect(x, y, size, size, 6.0, color(&u.color), None);
    let first: String = u.name.chars().take(1).collect();
    c.text(&first, x, y, size, size, Font { size: 14.0, bold: true }, 0xFFFF_FFFF, Center);
}

fn bar(c: &Canvas, t: &Theme, pct: f64, base: &str, x: f64, y: f64, w: f64, h: f64) {
    let fill = if pct >= 90.0 { "#E5484D" } else if pct >= 70.0 { "#F5A524" } else { base };
    c.round_rect(x, y, w, h, h / 2.0, if t.light { 0x2500_0000 } else { 0x35FF_FFFF }, None);
    // Pouco uso ainda aparece como um ponto inteiro.
    if pct > 0.0 { c.round_rect(x, y, (w * pct / 100.0).max(h), h, h / 2.0, color(fill), None); }
}

/// Painel de detalhes. Devolve a altura; com `draw` falso, só mede.
pub fn details(c: &Canvas, t: &Theme, usage: &[Usage], hint: &str, draw: Option<f64>) -> f64 {
    if let Some(h) = draw {
        c.round_rect(0.0, 0.0, DETAILS_W, h, 8.0, if t.light { 0xFFF9F9F9 } else { 0xFF2B2B2B }, Some(if t.light { 0xFFD5D5D5 } else { 0xFF454545 }));
    }
    let (x, w, mut y) = (16.0, DETAILS_W - 32.0, 14.0);
    let text = |s: &str, x: f64, y: f64, h: f64, size: f64, bold: bool, opacity: f64, align| {
        if draw.is_some() { c.text(s, x, y, DETAILS_W - 16.0 - x, h, Font { size, bold }, t.text(opacity), align); }
    };
    let divider = |y: f64| if draw.is_some() { c.round_rect(x, y, w, 1.0, 0.0, t.text(0.12), None); };
    for (i, u) in usage.iter().enumerate() {
        if i > 0 { y += 14.0; divider(y); y += 15.0; }
        if draw.is_some() { icon(c, u, x, y, 24.0); }
        text(&u.name, x + 34.0, y, 24.0, 15.0, true, 1.0, Left);
        text(&ago(now() - u.updated_at), x, y, 24.0, 11.5, false, 0.7, Right);
        y += 24.0;
        let mut group = None;
        for l in &u.limits {
            if l.group.is_some() && l.group != group {
                y += 12.0;
                if group.is_some() { divider(y); y += 11.0; }
                group = l.group.clone();
                text(group.as_deref().unwrap_or(""), x, y, 16.0, 12.0, true, 0.72, Left);
                y += 16.0;
            }
            y += 10.0;
            text(match l.label.as_str() { "5h" => "Sessão (5 horas)", "7d" => "Semana (7 dias)", s => s }, x, y, 17.0, 12.5, false, 1.0, Left);
            text(&l.percent(), x, y, 17.0, 13.0, true, 1.0, Right);
            y += 21.0;
            if draw.is_some() { bar(c, t, l.current(), &u.color, x, y, w, 6.0); }
            y += 6.0;
            let reset = reset_text(l);
            if !reset.is_empty() {
                y += 4.0;
                text(&reset, x, y, 15.0, 11.5, false, 0.7, Left);
                y += 15.0;
            }
        }
    }
    if usage.is_empty() { y += c.paragraph(hint, x, y, w, HINT_FONT, draw.map(|_| t.text(0.9))); }
    y + 14.0
}

fn reset_text(l: &Limit) -> String {
    if l.resets_at <= 0 { return String::new(); }
    if l.expired() { return "Já renovou; aguardando novo uso".into(); }
    let (at, today) = (native::local_time(l.resets_at), native::local_time(now()));
    let when = if at.same_day(&today) { format!("{:02}:{:02}", at.hour, at.minute) } else { format!("{:02}/{:02} {:02}:{:02}", at.day, at.month, at.hour, at.minute) };
    format!("Renova em {} ({when})", span(l.resets_at - now()))
}

fn span(secs: i64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    if d > 0 { format!("{d}d {h}h") } else if h > 0 { format!("{h}h {m}min") } else { format!("{}min", m.max(1)) }
}

fn ago(secs: i64) -> String {
    match secs { ..=59 => "agora".into(), ..=3599 => format!("há {}min", secs / 60), ..=86_399 => format!("há {}h", secs / 3600), _ => format!("há {}d", secs / 86_400) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tempos() {
        assert_eq!((span(30), span(3 * 3600 + 120), span(2 * 86_400 + 3600)), ("1min".into(), "3h 2min".into(), "2d 1h".into()));
        assert_eq!((ago(-5), ago(120), ago(7200), ago(200_000)), ("agora".into(), "há 2min".into(), "há 2h".into(), "há 2d".into()));
    }
    #[test]
    fn mostra_o_mais_usado_de_cada_periodo() {
        let l = |label: &str, p| Limit { label: label.into(), used_percent: p, resets_at: 0, group: None };
        let u = Usage { name: "x".into(), color: String::new(), updated_at: 0, limits: vec![l("5h", 1.0), l("7d", 7.0), l("5h", 9.0), l("7d", 2.0)] };
        assert_eq!(lines(&u, true).iter().map(|l| l.used_percent).collect::<Vec<_>>(), [9.0, 7.0]);
        assert_eq!(lines(&u, false).len(), 1);
    }
}
