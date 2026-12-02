//! WalkPlay HID PEQ protocol (CrinEar Protocol Micro / Max, TRN Black Pearl, TANCHJIM SPACE II, EPZ TP65,
//! Moondrop Echo-A). Port of Contour's WalkPlay.kt (Apache-2.0), itself a port of devicePEQ's
//! walkplayHidHandler.js (0BSD). Offsets are WebHID style: d[0] is the first byte after the report ID (0x4B).

use crate::devices::{Device, WriteSeq};
use crate::dsp::effective_preamp;
use crate::link::{Link, Progress, Result};
use crate::model::{Band, FilterType, PreampMode, Profile};
use crate::num::{js_round, to_i32};

pub const REPORT_ID: u8 = 0x4B;
pub const PAYLOAD: usize = 63;
const READ: u8 = 0x80;
const WRITE: u8 = 0x01;
const END: u8 = 0x00;
pub const CMD_GAIN: u8 = 0x03;
pub const CMD_PEQ: u8 = 0x09;
pub const CMD_VERSION: u8 = 0x0C;

pub fn payload(bytes: &[u8]) -> Vec<u8> {
    let mut d = vec![0u8; PAYLOAD];
    d[..bytes.len()].copy_from_slice(bytes);
    d
}

pub fn version_request() -> Vec<u8> {
    payload(&[READ, CMD_VERSION, END])
}
pub fn slot_request() -> Vec<u8> {
    payload(&[READ, CMD_PEQ, END])
}
pub fn band_request(i: u8) -> Vec<u8> {
    payload(&[READ, CMD_PEQ, 0, 0, i, END])
}
pub fn preamp_request() -> Vec<u8> {
    payload(&[READ, CMD_GAIN, END])
}

fn u16le(d: &[u8], i: usize) -> u16 {
    d[i] as u16 | (d[i + 1] as u16) << 8
}

pub fn is_reply(d: &[u8], cmd: u8) -> bool {
    d.len() >= 3 && d[0] == READ && d[1] == cmd
}
pub fn is_band_reply(d: &[u8], i: u8) -> bool {
    is_reply(d, CMD_PEQ) && d.len() >= 36 && d[4] == i
}

pub fn parse_version(d: &[u8]) -> String {
    d[3..6].iter().map(|b| *b as char).collect::<String>().trim_end_matches('\0').to_string()
}

/// One band as the DAC stores it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reg {
    pub index: u8,
    pub freq: u16,
    pub q256: u16,
    pub gain256: i16,
    pub kind: u8,
}

pub fn parse_band(d: &[u8]) -> Reg {
    Reg { index: d[4], freq: u16le(d, 27), q256: u16le(d, 29), gain256: u16le(d, 31) as i16, kind: d[33] }
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub version: String,
    pub slot: u8,
    pub bands: Vec<Reg>,
    pub preamp: i8,
}

// ---- biquad (computeIIRFilter): 5 x int32 LE Q30, b0 b1 b2 -a1 -a2 normalised by a0 ----
fn scaled(freq: f64, gain: f64, q: f64, code: u8, rate: f64) -> [f64; 5] {
    let a = 10f64.powf(gain / 20.0).sqrt();
    let w0 = freq * 6.283185307179586 / rate;
    let (s, c) = (w0.sin(), w0.cos());
    let alpha = s / (2.0 * q);
    let (b0, b1, b2, a0, a1, a2);
    if code == 1 || code == 3 {
        let sa = (s / 2.0) * ((a + 1.0 / a) * (1.0 / q - 1.0) + 2.0).sqrt();
        let k = 2.0 * a.sqrt() * sa;
        if code == 1 {
            b0 = a * ((a + 1.0) - (a - 1.0) * c + k);
            b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * c);
            b2 = a * ((a + 1.0) - (a - 1.0) * c - k);
            a0 = (a + 1.0) + (a - 1.0) * c + k;
            a1 = -2.0 * ((a - 1.0) + (a + 1.0) * c);
            a2 = (a + 1.0) + (a - 1.0) * c - k;
        } else {
            b0 = a * ((a + 1.0) + (a - 1.0) * c + k);
            b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * c);
            b2 = a * ((a + 1.0) + (a - 1.0) * c - k);
            a0 = (a + 1.0) - (a - 1.0) * c + k;
            a1 = 2.0 * ((a - 1.0) - (a + 1.0) * c);
            a2 = (a + 1.0) - (a - 1.0) * c - k;
        }
    } else if code == 4 || code == 5 {
        if code == 4 {
            b0 = (1.0 - c) / 2.0;
            b1 = 1.0 - c;
            b2 = (1.0 - c) / 2.0;
        } else {
            b0 = (1.0 + c) / 2.0;
            b1 = -(1.0 + c);
            b2 = (1.0 + c) / 2.0;
        }
        a0 = 1.0 + alpha;
        a1 = -2.0 * c;
        a2 = 1.0 - alpha;
    } else {
        b0 = 1.0 + alpha * a;
        b1 = -2.0 * c;
        b2 = 1.0 - alpha * a;
        a0 = 1.0 + alpha / a;
        a1 = -2.0 * c;
        a2 = 1.0 - alpha / a;
    }
    const S: f64 = 1073741824.0;
    [b0 / a0 * S, b1 / a0 * S, b2 / a0 * S, -a1 / a0 * S, -a2 / a0 * S]
}

pub fn compute_iir(freq: f64, gain: f64, q: f64, code: u8, rate: f64, wrap: bool) -> Result<[u8; 20]> {
    let v = scaled(freq, gain, q, code, rate);
    if !v.iter().all(|x| x.is_finite()) {
        return Err(format!("The {freq} Hz filter has no valid biquad at Q {q} (shelf Q too high for this gain).").into());
    }
    let mut out = [0u8; 20];
    for (i, x) in v.iter().enumerate() {
        let k = if i < 3 { js_round(*x) } else { -js_round(-*x) };
        if !wrap && !(-2147483648.0..=2147483647.0).contains(&k) {
            return Err(format!("The {freq} Hz filter overflows the DAC's coefficient range; lower the gain or change Q.").into());
        }
        out[i * 4..i * 4 + 4].copy_from_slice(&to_i32(k).to_le_bytes());
    }
    Ok(out)
}

/// A band as it will be written.
#[derive(Clone, Debug)]
pub struct PlanBand {
    pub index: u8,
    pub freq: f64,
    pub gain: f64,
    pub q: f64,
    pub code: u8,
    pub q_scale: f64,
    pub rate: f64,
    pub wrap: bool,
}

/// A band as the registers will hold it.
pub fn registers(w: &PlanBand) -> Reg {
    Reg {
        index: w.index,
        freq: (to_i32(w.freq) & 0xFFFF) as u16,
        q256: (to_i32(js_round(w.q * w.q_scale * 256.0)) & 0xFFFF) as u16,
        gain256: (to_i32(js_round(w.gain * 256.0)) & 0xFFFF) as u16 as i16,
        kind: w.code,
    }
}

pub fn band_write_report(w: &PlanBand, slot: u8, len_byte: u8) -> Result<Vec<u8>> {
    let bq = compute_iir(w.freq, w.gain, w.q, w.code, w.rate, w.wrap)?;
    let r = registers(w);
    let g = r.gain256 as u16;
    let mut d = vec![0u8; PAYLOAD];
    d[..7].copy_from_slice(&[WRITE, CMD_PEQ, len_byte, 0, w.index, 0, 0]);
    d[7..27].copy_from_slice(&bq);
    d[27..37].copy_from_slice(&[r.freq as u8, (r.freq >> 8) as u8, r.q256 as u8, (r.q256 >> 8) as u8, g as u8, (g >> 8) as u8, w.code, 0, slot, END]);
    Ok(d)
}

pub fn preamp_write_report(db: f64) -> Vec<u8> {
    payload(&[WRITE, CMD_GAIN, 0x02, 0x00, (to_i32(js_round(db)) & 0xFF) as u8])
}
fn temp_write() -> Vec<u8> {
    payload(&[WRITE, 0x0A, 0x04, 0x00, 0x00, 0xFF, 0xFF, END])
}

pub struct Step {
    pub data: Vec<u8>,
    pub wait: u32,
    pub what: String,
}

pub struct Plan {
    pub bands: Vec<PlanBand>,
    pub preamp: f64,
    pub warnings: Vec<String>,
}

/// The reports of a full send, per the device's proven sequence.
pub fn write_steps(dev: &Device, plan: &Plan, slot: u8, current: Option<&[Reg]>) -> Result<Vec<Step>> {
    let band_len = dev.band_len;
    let mut steps = Vec::new();
    let step = |data, wait, what: &str| Step { data, wait, what: what.into() };
    match dev.write_seq {
        WriteSeq::Tp65 => {
            let changed: Vec<&PlanBand> = plan
                .bands
                .iter()
                .filter(|b| {
                    let r = registers(b);
                    match current.and_then(|c| c.get(b.index as usize)) {
                        Some(c) => c.freq != r.freq || c.q256 != r.q256 || c.gain256 != r.gain256 || c.kind != r.kind,
                        None => true,
                    }
                })
                .collect();
            for (i, b) in changed.iter().enumerate() {
                let wait = if i == changed.len() - 1 { 120 } else { 20 };
                steps.push(step(band_write_report(b, slot, 0x18)?, wait, &format!("band {}", b.index + 1)));
            }
            steps.push(step(temp_write(), 250, "apply"));
        }
        WriteSeq::Trn => {
            for b in &plan.bands {
                steps.push(step(band_write_report(b, slot, band_len)?, 25, &format!("band {}", b.index + 1)));
            }
            steps.push(step(temp_write(), 50, "commit"));
            steps.push(step(preamp_write_report(plan.preamp), 50, "preamp"));
            steps.push(step(payload(&[WRITE, 0x01, END]), 200, "flash EQ"));
            steps.push(step(payload(&[WRITE, 0x04, END]), 200, "flash preamp"));
        }
        WriteSeq::DevicePeq => {
            for (i, b) in plan.bands.iter().enumerate() {
                let wait = if i == plan.bands.len() - 1 { 120 } else { 20 };
                steps.push(step(band_write_report(b, slot, band_len)?, wait, &format!("band {}", b.index + 1)));
            }
            steps.push(step(preamp_write_report(plan.preamp), 50, "preamp"));
            steps.push(step(payload(&[WRITE, 0x05, END]), 20, "commit 1"));
            steps.push(step(payload(&[WRITE, 0x17, END]), 20, "commit 2"));
            steps.push(step(temp_write(), 50, "temp write"));
            steps.push(step(payload(&[WRITE, 0x01, 0x01, END]), 200, "flash"));
        }
    }
    Ok(steps)
}

/// Profile -> what goes to the DAC: every slot of the bank, the preamp register (whole dB, rounded down).
/// Which planned registers the DAC does not hold (empty when it holds exactly this plan).
pub fn mismatches(dev: &Device, p: &Plan, a: &State) -> Vec<String> {
    let mut problems = Vec::new();
    for b in &p.bands {
        let e = registers(b);
        match a.bands.get(b.index as usize) {
            Some(x) if x.freq == e.freq && x.q256 == e.q256 && x.gain256 == e.gain256 && x.kind == e.kind => {}
            _ => problems.push(format!("band {}", b.index + 1)),
        }
    }
    if dev.preamp.writable && a.preamp as f64 != p.preamp {
        problems.push("preamp".into());
    }
    problems
}

pub fn plan(dev: &Device, profile: &Profile) -> Result<Plan> {
    let active: Vec<&Band> = profile.active_bands().collect();
    if active.len() > dev.bands {
        return Err(format!("{} takes at most {} bands.", dev.name, dev.bands).into());
    }
    let mut hs_offset = 0.0;
    let mut warnings = Vec::new();
    let mut bands = Vec::new();
    for i in 0..dev.bands {
        let Some(b) = active.get(i) else {
            let (freq, q) = dev.flat[i];
            bands.push(PlanBand { index: i as u8, freq, gain: 0.0, q, code: 2, q_scale: 1.0, rate: dev.coef_rate, wrap: dev.wrap_q30 });
            continue;
        };
        if !dev.has_type(b.kind) {
            return Err(format!("Band {}: filter type {} is not supported by {}.", i + 1, b.kind.code(), dev.name).into());
        }
        let (mut kind, mut gain) = (b.kind, b.eff_gain());
        if dev.hs_as_ls && kind == FilterType::HS {
            kind = FilterType::LS;
            hs_offset += gain;
            gain = -gain;
        }
        bands.push(PlanBand {
            index: i as u8,
            freq: js_round(b.freq),
            gain,
            q: b.q,
            code: dev.type_code(kind).unwrap_or(2),
            q_scale: dev.q_scale(kind),
            rate: dev.coef_rate,
            wrap: dev.wrap_q30,
        });
    }
    let mut pre = (effective_preamp(profile, dev.shelf_form) + hs_offset + 1e-6).floor();
    if !dev.preamp.writable {
        pre = 0.0;
    }
    if pre > dev.preamp.max {
        warnings.push(format!("Preamp limited to {} dB (the curve plays slightly quieter).", dev.preamp.max));
        pre = dev.preamp.max;
    }
    if pre < dev.preamp.min {
        warnings.push(format!("Preamp limited to {} dB.", dev.preamp.min));
        pre = dev.preamp.min;
    }
    for b in &bands {
        compute_iir(b.freq, b.gain, b.q, b.code, b.rate, b.wrap)?; // validate before anything is sent
    }
    Ok(Plan { bands, preamp: pre, warnings })
}

/// Registers read from the DAC -> an editable profile (intended domain).
pub fn to_profile(dev: &Device, state: &State) -> Profile {
    let mut code_to_type: Vec<(u8, FilterType)> = Vec::new();
    for (t, c) in dev.types {
        match code_to_type.iter_mut().find(|(x, _)| x == c) {
            None => code_to_type.push((*c, *t)),
            Some(e) if *t != FilterType::HS => e.1 = *t,
            _ => {}
        }
    }
    if dev.type_code(FilterType::HS) == Some(3) {
        match code_to_type.iter_mut().find(|(x, _)| *x == 3) {
            Some(e) => e.1 = FilterType::HS,
            None => code_to_type.push((3, FilterType::HS)),
        }
    }
    let mut p = Profile::new("");
    for (i, r) in state.bands.iter().enumerate() {
        if r.freq == 0 || r.freq == 0xFFFF || r.q256 == 0 {
            continue;
        }
        let kind = code_to_type.iter().find(|(c, _)| *c == r.kind).map(|x| x.1).unwrap_or(FilterType::PK);
        let gain = js_round(r.gain256 as f64 / 256.0 * 100.0) / 100.0;
        let is_flat = kind == FilterType::PK
            && gain == 0.0
            && dev.flat.get(i).is_some_and(|(f, q)| r.freq as f64 == *f && (r.q256 as f64 - js_round(q * 256.0)).abs() <= 1.0);
        if is_flat {
            continue;
        }
        let q = js_round(r.q256 as f64 / 256.0 / dev.q_scale(kind) * 1000.0) / 1000.0;
        p.bands.push(Band::new(kind, r.freq as f64, if kind.is_pass() { 0.0 } else { gain }, q));
    }
    p.preamp = state.preamp as f64;
    p.preamp_mode = PreampMode::Manual;
    p
}

pub struct WriteResult {
    pub ok: bool,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    pub state: State,
}

pub struct Session<L: Link> {
    pub dev: &'static Device,
    pub link: L,
}

impl<L: Link> Session<L> {
    pub fn new(dev: &'static Device, link: L) -> Self {
        Session { dev, link }
    }

    async fn ask(&self, data: Vec<u8>, m: impl Fn(&[u8]) -> bool + 'static, timeout: u32) -> Result<Vec<u8>> {
        self.link.request(REPORT_ID, &data, Box::new(move |id, d| id == REPORT_ID && m(d)), timeout).await
    }

    pub async fn read(&self) -> Result<State> {
        let version = parse_version(&self.ask(version_request(), |d| is_reply(d, CMD_VERSION) && d.len() >= 6, 2000).await?);
        let slot = self.ask(slot_request(), |d| is_reply(d, CMD_PEQ) && d.len() >= 36, 600).await?[35];
        let mut bands = Vec::new();
        for i in 0..self.dev.bands as u8 {
            let d = match self.ask(band_request(i), move |x| is_band_reply(x, i), 600).await {
                Ok(d) => d,
                Err(_) => {
                    self.link.sleep(60).await;
                    self.ask(band_request(i), move |x| is_band_reply(x, i), 600).await?
                }
            };
            bands.push(parse_band(&d));
        }
        let preamp = self.ask(preamp_request(), |d| is_reply(d, CMD_GAIN) && d.len() >= 5, 600).await?[4] as i8;
        Ok(State { version, slot, bands, preamp })
    }

    pub async fn write(&self, profile: &Profile, progress: Progress<'_>) -> Result<WriteResult> {
        let dev = self.dev;
        let p = plan(dev, profile)?;
        let before = self.read().await?;
        let steps = write_steps(dev, &p, before.slot, Some(&before.bands))?;
        for (i, s) in steps.iter().enumerate() {
            self.link.send(REPORT_ID, &s.data).await?;
            progress(i + 1, steps.len() + 1, &s.what);
            self.link.sleep(s.wait).await;
        }
        let after = self.read().await?;
        progress(steps.len() + 1, steps.len() + 1, "verify");
        let mut problems = mismatches(dev, &p, &after);
        if after.slot != before.slot {
            problems.push("slot".into());
        }
        Ok(WriteResult { ok: problems.is_empty(), problems, warnings: p.warnings, state: after })
    }
}

