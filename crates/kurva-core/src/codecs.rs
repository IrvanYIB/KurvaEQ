//! Text formats: Equalizer APO / AutoEQ / squig.link parametric text, generic JSON, frequency-response CSV.

use crate::dsp::Curve;
use crate::model::{Band, FilterType, Profile};
use crate::num::{js_round, parse_float, to_fixed};

#[derive(Debug, Clone)]
pub struct Parsed {
    pub bands: Vec<Band>,
    pub preamp: f64,
    /// Number of `Channel:` sections seen (two-channel files use the first).
    pub channels: usize,
}

fn type_from_apo(s: &str) -> Option<Option<FilterType>> {
    use FilterType::*;
    Some(match s {
        "PK" | "PEQ" => Some(PK),
        "LS" | "LSC" | "LSQ" => Some(LS),
        "HS" | "HSC" | "HSQ" => Some(HS),
        "LP" | "LPQ" => Some(LP),
        "HP" | "HPQ" => Some(HP),
        "BP" => Some(BP),
        "AP" => Some(AP),
        "NO" => None,
        _ => return None,
    })
}

fn type_to_apo(t: FilterType) -> &'static str {
    use FilterType::*;
    match t {
        PK => "PK",
        LS => "LSC",
        HS => "HSC",
        LP => "LPQ",
        HP => "HPQ",
        BP => "BP",
        AP => "AP",
    }
}

/// `key` (case-insensitive) followed by optional spaces and a number made of `chars`; returns the number text and the rest.
fn number_after<'a>(s: &'a str, key: &str, signed: bool) -> Option<(f64, &'a str)> {
    let lower = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(pos) = lower[from..].find(key) {
        let start = from + pos + key.len();
        let rest = &s[start..];
        let trimmed = rest.trim_start();
        let tb = trimmed.as_bytes();
        let mut i = 0;
        if signed && i < tb.len() && (tb[i] == b'-' || tb[i] == b'+') {
            i += 1;
        }
        let d0 = i;
        while i < tb.len() && (tb[i].is_ascii_digit() || tb[i] == b'.') {
            i += 1;
        }
        if i > d0 {
            let v = parse_float(&trimmed[..i]);
            if v.is_finite() {
                return Some((v, &trimmed[i..]));
            }
        }
        from = start;
    }
    None
}

fn strip_prefix_ci<'a>(s: &'a str, p: &str) -> Option<&'a str> {
    if s.len() >= p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p) {
        Some(&s[p.len()..])
    } else {
        None
    }
}

/// Parse Equalizer APO / AutoEQ / squig.link text. Two-channel files: the first channel is used.
pub fn parse_apo(text: &str) -> Result<Parsed, String> {
    let mut out = Parsed { bands: vec![], preamp: 0.0, channels: 0 };
    let (mut channel_seen, mut skipping, mut saw_preamp) = (false, false, false);
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "channel") {
            if let Some(v) = rest.trim_start().strip_prefix(':') {
                if !v.trim().is_empty() {
                    out.channels += 1;
                    if !channel_seen {
                        channel_seen = true;
                    } else {
                        skipping = true;
                    }
                    continue;
                }
            }
        }
        if skipping {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "preamp") {
            if let Some(v) = rest.trim_start().strip_prefix(':') {
                let v = v.trim_start();
                let n = parse_float(v);
                let after = v.trim_start_matches(|c: char| c == '+' || c == '-' || c == '.' || c.is_ascii_digit()).trim_start();
                if n.is_finite() && strip_prefix_ci(after, "db").is_some() {
                    if !saw_preamp {
                        out.preamp = n;
                        saw_preamp = true;
                    }
                    continue;
                }
            }
        }
        let Some(rest) = strip_prefix_ci(line, "filter") else { continue };
        let rest = rest.trim_start().trim_start_matches(|c: char| c.is_ascii_digit()).trim_start();
        let Some(rest) = rest.strip_prefix(':') else { continue };
        // Words may be separated by runs of spaces or tabs (aligned files).
        let rest = rest.trim_start();
        let Some((onoff, rest)) = rest.split_once(char::is_whitespace) else { continue };
        let rest = rest.trim_start();
        let Some((kind, params)) = rest.split_once(char::is_whitespace) else { continue };
        let on = if onoff.eq_ignore_ascii_case("on") {
            true
        } else if onoff.eq_ignore_ascii_case("off") {
            false
        } else {
            continue;
        };
        if !kind.chars().all(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        let Some(Some(kind)) = type_from_apo(&kind.to_ascii_uppercase()) else { continue };
        let fc = number_after(params, "fc", false).filter(|(_, r)| strip_prefix_ci(r.trim_start(), "hz").is_some());
        let Some((fc, _)) = fc else { continue };
        let gain = number_after(params, "gain", true).filter(|(_, r)| strip_prefix_ci(r.trim_start(), "db").is_some()).map(|x| x.0);
        let q = number_after(params, "q", false).map(|x| x.0);
        let mut b = Band::new(kind, fc, gain.unwrap_or(0.0), q.unwrap_or(0.707));
        b.enabled = on;
        out.bands.push(b);
    }
    if out.bands.is_empty() {
        return Err("No \"Filter N: ON PK Fc … Hz Gain … dB Q …\" lines found.".into());
    }
    Ok(out)
}

pub fn to_apo(p: &Profile, preamp_db: f64) -> String {
    let mut lines = vec![format!("Preamp: {} dB", to_fixed(preamp_db, 1))];
    for (i, b) in p.bands.iter().enumerate() {
        let gain = if b.kind.is_pass() { String::new() } else { format!(" Gain {} dB", to_fixed(b.gain, 1)) };
        lines.push(format!(
            "Filter {}: {} {} Fc {} Hz{} Q {}",
            i + 1,
            if b.enabled { "ON" } else { "OFF" },
            type_to_apo(b.kind),
            js_round(b.freq),
            gain,
            to_fixed(b.q, 2)
        ));
    }
    lines.join("\n") + "\n"
}

fn num(v: Option<&serde_json::Value>) -> Option<f64> {
    match v? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                t.parse().ok()
            }
        }
        serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        serde_json::Value::Null => Some(0.0),
        _ => None,
    }
}

/// Generic JSON: {preamp, filters:[{type,freq,gain,q}]} (EQ by Ear-like / devicePEQ-like).
/// The first of `keys` that is present and not null, like JS `a ?? b ?? c`.
fn pick<'a>(v: &'a serde_json::Value, keys: &[&str]) -> Option<&'a serde_json::Value> {
    keys.iter().filter_map(|k| v.get(*k)).find(|x| !x.is_null())
}

/// JS truthiness of a JSON value (`if (x)`): false, null, 0, NaN and "" are false.
fn truthy(v: &serde_json::Value) -> bool {
    use serde_json::Value::*;
    match v {
        Null => false,
        Bool(b) => *b,
        Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        String(s) => !s.is_empty(),
        Array(_) | Object(_) => true,
    }
}

pub fn parse_json_eq(text: &str) -> Result<Parsed, String> {
    let j: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let list = ["filters", "bands", "eq", "peq"].iter().find_map(|k| j.get(*k).and_then(|v| v.as_array())).or(j.as_array());
    let Some(list) = list else { return Err("The JSON has no \"filters\" list.".into()) };
    let mut bands = Vec::new();
    for f in list {
        // JS `f.type || f.filterType || 'PK'`: an empty or null type falls through.
        let t = ["type", "filterType"].iter().filter_map(|k| f.get(*k).and_then(|v| v.as_str())).find(|s| !s.is_empty()).unwrap_or("PK");
        let t: String = t.to_ascii_uppercase().chars().filter(|c| !c.is_whitespace()).collect();
        use FilterType::*;
        let kind = match t.as_str() {
            "LSQ" | "LS" | "LOWSHELF" | "LOW_SHELF" => LS,
            "HSQ" | "HS" | "HIGHSHELF" | "HIGH_SHELF" => HS,
            "LP" | "LOWPASS" => LP,
            "HP" | "HIGHPASS" => HP,
            _ => PK,
        };
        let freq = num(pick(f, &["freq", "frequency", "fc"])).unwrap_or(f64::NAN);
        if freq.is_nan() || freq <= 0.0 {
            continue;
        }
        let gain = pick(f, &["gain", "gainDb"]).map_or(0.0, |v| num(Some(v)).unwrap_or(f64::NAN));
        let q = pick(f, &["q", "Q"]).map_or(0.707, |v| num(Some(v)).unwrap_or(f64::NAN));
        let disabled = f.get("disabled").is_some_and(truthy);
        let mut b = Band::new(kind, freq, gain, q);
        b.enabled = !(disabled || f.get("enabled").and_then(|v| v.as_bool()) == Some(false));
        bands.push(b);
    }
    let preamp = pick(&j, &["preamp", "pregain", "preampDb"]).map_or(0.0, |v| num(Some(v)).unwrap_or(f64::NAN));
    Ok(Parsed { bands, preamp, channels: 0 })
}

pub fn parse_eq_text(text: &str) -> Result<Parsed, String> {
    let t = text.trim();
    if t.starts_with('{') || t.starts_with('[') {
        parse_json_eq(t)
    } else {
        parse_apo(t)
    }
}

/// Frequency response: "freq, dB" per line (squig.link, REW, AutoEQ CSV). Header lines are skipped.
pub fn parse_fr(text: &str) -> Result<Curve, String> {
    let mut pts = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() && (b[i].is_ascii_digit() || b"..eE+".contains(&b[i])) {
            i += 1;
        }
        if i == 0 {
            continue;
        }
        let first = &line[..i];
        let mut j = i;
        while j < b.len() && (b[j] == b' ' || b[j] == b',' || b[j] == b';' || b[j] == b'\t') {
            j += 1;
        }
        if j == i {
            continue;
        }
        let mut k = j;
        if k < b.len() && (b[k] == b'-' || b[k] == b'+') {
            k += 1;
        }
        let d = k;
        while k < b.len() && (b[k].is_ascii_digit() || b".eE+-".contains(&b[k])) {
            k += 1;
        }
        if k == d {
            continue;
        }
        let f = parse_float(first);
        let v = parse_float(&line[j..k]);
        if f > 0.0 && v.is_finite() {
            pts.push((f, v));
        }
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    if pts.len() < 10 {
        return Err("A frequency-response file needs at least 10 \"frequency, dB\" lines.".into());
    }
    Ok(pts)
}
