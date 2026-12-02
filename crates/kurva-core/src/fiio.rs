//! FiiO / JadeAudio / SnowSky HID PEQ protocol (KA15, K13 R2R, Melody, Tiny A, JIEZI, RETRO NANO, JA11).
//! Port of Contour's FiioCodec.kt / NativeSession.kt (Apache-2.0), from devicePEQ's fiioUsbHidHandler.js (0BSD).
//! Frame: HDR1 HDR2 00 SEQ CMD LEN DATA... CRC EE   (bb 0b = get, aa 0a = set)

use crate::devices::{Device, SlotNames};
use crate::dsp::effective_preamp;
use crate::link::{Error, Link, Progress, Result};
use crate::model::{Band, FilterType, PreampMode, Profile};
use crate::num::js_round;
use std::cell::Cell;
use std::collections::BTreeMap;

pub const BAND: u8 = 0x15;
pub const SLOT: u8 = 0x16;
pub const PREAMP: u8 = 0x17;
pub const COUNT: u8 = 0x18;
pub const SAVE: u8 = 0x19;
pub const NAME: u8 = 0x30;

pub fn crc8_maxim(bytes: &[u8]) -> u8 {
    let mut crc: u8 = 0;
    for b in bytes {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8C } else { crc >> 1 };
        }
    }
    crc
}

/// Frame builder; the sequence counter only matters on checksummed DACs.
pub struct Codec {
    checksum: bool,
    pub seq: Cell<u8>,
}

impl Codec {
    pub fn new(dev: &Device) -> Self {
        Codec { checksum: dev.checksum, seq: Cell::new(0) }
    }
    fn frame(&self, cmd: u8, data: &[u8], set: bool) -> Vec<u8> {
        let hdr: [u8; 2] = if set { [0xAA, 0x0A] } else { [0xBB, 0x0B] };
        let mut f = vec![hdr[0], hdr[1], 0];
        if !self.checksum {
            f.extend([0, cmd, data.len() as u8]);
            f.extend_from_slice(data);
            f.extend([0, 0xEE]);
            return f;
        }
        let s = self.seq.get();
        self.seq.set(s.wrapping_add(1));
        f.extend([s, cmd, data.len() as u8]);
        f.extend_from_slice(data);
        let c = crc8_maxim(&f);
        f.extend([c, 0xEE]);
        f
    }
    pub fn query(&self, cmd: u8, data: &[u8]) -> Vec<u8> {
        self.frame(cmd, data, false)
    }
    pub fn set(&self, cmd: u8, data: &[u8]) -> Vec<u8> {
        self.frame(cmd, data, true)
    }
}

/// Logical reply length by command (stale bytes after EE are ignored).
fn data_len(cmd: u8) -> Option<usize> {
    match cmd {
        SLOT | COUNT | SAVE => Some(1),
        PREAMP => Some(2),
        BAND => Some(8),
        NAME => Some(10),
        _ => None,
    }
}

pub fn is_get_reply(d: &[u8], cmd: u8, idx: Option<u8>) -> bool {
    if d.len() < 8 || d[0] != 0xBB || d[1] != 0x0B || d[4] != cmd {
        return false;
    }
    if (cmd == BAND || cmd == NAME) && idx.is_some_and(|i| d[6] != i) {
        return false;
    }
    data_len(cmd).is_some_and(|n| d.len() >= n + 8)
}

fn word(d: &[u8], i: usize) -> u16 {
    (d[i] as u16) << 8 | d[i + 1] as u16
}
fn sword(d: &[u8], i: usize) -> i16 {
    word(d, i) as i16
}
fn pair(v: u16) -> [u8; 2] {
    [(v >> 8) as u8, v as u8]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reg {
    pub index: u8,
    pub gain10: i32,
    pub freq: u16,
    pub q100: u16,
    pub kind: u8,
}

pub fn parse_band(d: &[u8]) -> Reg {
    Reg { index: d[6], gain10: sword(d, 7) as i32, freq: word(d, 9), q100: word(d, 11), kind: d[13] }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct State {
    pub slot: u8,
    pub count: u8,
    pub preamp10: i32,
    pub bands: Vec<Reg>,
    pub bypass: bool,
    pub names: BTreeMap<u8, String>,
}

pub struct Plan {
    pub slot: u8,
    pub count: u8,
    pub preamp10: i32,
    pub bands: Vec<Reg>,
    pub preamp_db: f64,
    pub warnings: Vec<String>,
}

/// Profile -> registers (intended -> native: Q x the DAC's measured Q scale, preamp + offset).
pub fn plan(dev: &Device, profile: &Profile, target_slot: u8) -> Result<Plan> {
    let mut list: Vec<Band> = profile.active_bands().cloned().collect();
    if list.len() > dev.bands {
        return Err(format!("{} takes at most {} bands.", dev.name, dev.bands).into());
    }
    if dev.fixed_band_count {
        while list.len() < dev.bands {
            list.push(Band::new(FilterType::PK, 100.0, 0.0, 1.0));
        }
    }
    let mut bands = Vec::new();
    for (i, b) in list.iter().enumerate() {
        let Some(code) = dev.type_code(b.kind) else {
            return Err(format!("Band {}: filter type {} is not supported by {}.", i + 1, b.kind.code(), dev.name).into());
        };
        if !(b.freq.is_finite() && b.gain.is_finite() && b.q.is_finite()) {
            return Err(format!("Band {}: frequency, gain or Q is not a number.", i + 1).into());
        }
        let gain10 = if b.kind.is_pass() { 0 } else { (b.gain * 10.0 + 1e-6).floor() as i32 };
        let qn = b.q * dev.q_scale(b.kind);
        if qn < dev.q_reg.0 - 1e-9 || qn > dev.q_reg.1 + 1e-9 {
            return Err(format!("Band {}: Q {} is outside the DAC's range.", i + 1, b.q).into());
        }
        bands.push(Reg { index: i as u8, gain10, freq: js_round(b.freq) as u16, q100: (qn * 100.0 + 0.5).floor() as u16, kind: code });
    }
    let mut warnings = Vec::new();
    let pre = effective_preamp(profile, dev.shelf_form);
    let mut pre = if dev.preamp.whole { (pre + 1e-6).floor() } else { (pre * 10.0 + 1e-6).floor() / 10.0 };
    if pre > dev.preamp.max {
        warnings.push(format!("Preamp limited to {} dB.", dev.preamp.max));
        pre = dev.preamp.max;
    }
    if pre < dev.preamp.min {
        warnings.push(format!("Preamp limited to {} dB.", dev.preamp.min));
        pre = dev.preamp.min;
    }
    let preamp10 = js_round(pre * 10.0) as i32 + js_round(dev.preamp.offset * 10.0) as i32;
    Ok(Plan { slot: target_slot, count: bands.len() as u8, preamp10, bands, preamp_db: pre, warnings })
}

fn q_slack(q: u16) -> i32 {
    1 + (q / 250) as i32
}

pub fn matches(e: &Plan, a: &State) -> bool {
    if e.slot != a.slot || e.count != a.count || e.preamp10 != a.preamp10 {
        return false;
    }
    e.bands.iter().enumerate().all(|(i, e)| {
        a.bands.get(i).is_some_and(|a| a.freq == e.freq && a.gain10 == e.gain10 && a.kind == e.kind && (a.q100 as i32 - e.q100 as i32).abs() <= q_slack(e.q100))
    })
}

pub fn to_profile(dev: &Device, state: &State) -> Profile {
    let by_code = |c: u8| dev.types.iter().rev().find(|(_, x)| *x == c).map(|(t, _)| *t).unwrap_or(FilterType::PK);
    let mut p = Profile::new("");
    for r in &state.bands {
        if r.freq == 0 {
            continue;
        }
        let kind = by_code(r.kind);
        if kind == FilterType::PK && r.gain10 == 0 && r.freq == 100 && (r.q100 as f64 - js_round(dev.q_scale(FilterType::PK) * 100.0)).abs() <= 1.0 {
            continue; // neutral padding
        }
        let q = js_round(r.q100 as f64 / 100.0 / dev.q_scale(kind) * 1000.0) / 1000.0;
        p.bands.push(Band::new(kind, r.freq as f64, if kind.is_pass() { 0.0 } else { r.gain10 as f64 / 10.0 }, q));
    }
    p.preamp = (state.preamp10 as f64 - js_round(dev.preamp.offset * 10.0)) / 10.0;
    p.preamp_mode = PreampMode::Manual;
    p
}

/// Name as the DAC stores it: A–Z and 0–9, accents folded, cut to `len`.
pub fn clean_name(name: &str, len: usize) -> String {
    let fold = |c: char| -> Option<char> {
        let c = match c {
            'à'..='å' | 'À'..='Å' => 'A',
            'ç' | 'Ç' => 'C',
            'è'..='ë' | 'È'..='Ë' => 'E',
            'ì'..='ï' | 'Ì'..='Ï' => 'I',
            'ñ' | 'Ñ' => 'N',
            'ò'..='ö' | 'Ò'..='Ö' => 'O',
            'ù'..='ü' | 'Ù'..='Ü' => 'U',
            'ý' | 'ÿ' | 'Ý' => 'Y',
            c => c.to_ascii_uppercase(),
        };
        (c.is_ascii_uppercase() || c.is_ascii_digit()).then_some(c)
    };
    name.chars().filter_map(fold).take(len).collect()
}

pub struct WriteResult {
    pub ok: bool,
    /// The DAC left the bus after saving (JA11); read it again after replugging to verify.
    pub pending: bool,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    pub state: Option<State>,
}

pub struct Session<L: Link> {
    pub dev: &'static Device,
    pub link: L,
    pub codec: Codec,
}

impl<L: Link> Session<L> {
    pub fn new(dev: &'static Device, link: L) -> Self {
        Session { dev, link, codec: Codec::new(dev) }
    }

    fn rid(&self) -> u8 {
        self.dev.report_id
    }

    async fn q(&self, cmd: u8, data: &[u8]) -> Result<Vec<u8>> {
        let idx = data.first().copied();
        let f = self.codec.query(cmd, data);
        if self.dev.snowsky {
            self.link.drain(self.rid(), 5).await;
        }
        let rid = self.rid();
        self.link.request(rid, &f, Box::new(move |id, d| id == rid && is_get_reply(d, cmd, idx)), 700).await
    }

    async fn retry<T>(&self, f: impl AsyncFn() -> Result<T>) -> Result<T> {
        let mut last = Error::Timeout;
        for _ in 0..6 {
            match f().await {
                Ok(v) => return Ok(v),
                Err(e) if e.is_timeout() => {
                    last = e;
                    self.link.sleep(400).await;
                }
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }

    async fn set_frame(&self, cmd: u8, data: &[u8], require_echo: bool) -> Result<()> {
        let f = self.codec.set(cmd, data);
        let rid = self.rid();
        if !self.dev.consume_echoes {
            self.link.send(rid, &f).await?;
            if self.dev.write_gap_ms > 0 {
                self.link.sleep(self.dev.write_gap_ms).await;
            }
            return Ok(());
        }
        match self.link.request(rid, &f, Box::new(move |id, d| id == rid && d.len() > 4 && d[0] == 0xAA && d[1] == 0x0A && d[4] == cmd), 600).await {
            Ok(_) => Ok(()),
            Err(e) if require_echo || !e.is_timeout() => Err(e),
            Err(_) => Ok(()),
        }
    }

    fn sorted_user(&self) -> Vec<u8> {
        let mut v = self.dev.slots.user.clone();
        v.sort();
        v
    }

    fn name_index(&self, slot: u8) -> u8 {
        if self.dev.slots.names == SlotNames::Slot {
            slot
        } else {
            self.sorted_user().iter().position(|s| *s == slot).unwrap_or(0) as u8
        }
    }

    pub async fn read_names(&self) -> BTreeMap<u8, String> {
        let s = &self.dev.slots;
        let mut out = BTreeMap::new();
        if s.names == SlotNames::None {
            return out;
        }
        for slot in self.sorted_user() {
            if let Ok(d) = self.q(NAME, &[self.name_index(slot)]).await {
                let name: String =
                    d.iter().skip(7).take(s.name_length).take_while(|b| **b != 0).filter(|b| (0x20..0x7F).contains(*b)).map(|b| *b as char).collect();
                out.insert(slot, name);
            } // names are cosmetic
        }
        out
    }

    /// Read the active bank. With `expected`, the DAC's own answer for the active slot is checked before and
    /// after the bands are read, so data is never labelled with a slot it did not come from.
    pub async fn read_body(&self, expected: Option<u8>) -> Result<State> {
        let slot = self.q(SLOT, &[]).await?[6];
        if let Some(e) = expected {
            if slot != e {
                return Err(format!("The DAC is on slot {slot}, not {e}; was a button pressed on the DAC? Try again.").into());
            }
        }
        let st = self.read_bank(slot).await?;
        if expected.is_some() {
            let closing = self.q(SLOT, &[]).await?[6];
            if closing != slot {
                return Err(format!("The DAC switched from slot {slot} to {closing} while it was being read; was a button pressed on the DAC? Try again.").into());
            }
        }
        Ok(st)
    }

    async fn read_bank(&self, slot: u8) -> Result<State> {
        let count = self.q(COUNT, &[]).await?[6];
        let pd = if self.dev.bypass_preamp_answers_as_count && Some(slot) == self.dev.slots.bypass {
            let rid = self.rid();
            let f = self.codec.query(PREAMP, &[]);
            let pd = self
                .link
                .request(rid, &f, Box::new(move |id, d| id == rid && d.len() >= 8 && d[0] == 0xBB && (d[4] == PREAMP || (d[4] == COUNT && d[6] == 0))), 700)
                .await?;
            if pd[4] == COUNT {
                return Ok(State { slot, count, bypass: true, ..Default::default() });
            }
            pd
        } else {
            self.q(PREAMP, &[]).await?
        };
        let preamp10 = sword(&pd, 6) as i32;
        let mut bands = Vec::new();
        for i in 0..count {
            bands.push(parse_band(&self.q(BAND, &[i]).await?));
        }
        Ok(State { slot, count, preamp10, bands, bypass: false, names: BTreeMap::new() })
    }

    pub async fn read(&self) -> Result<State> {
        let early = self.dev.slots.names == SlotNames::Index;
        let names = if early { self.read_names().await } else { BTreeMap::new() };
        let mut st = self.retry(async || self.read_body(None).await).await?;
        if !self.dev.snowsky && !st.bypass {
            let closing = self.q(SLOT, &[]).await?[6];
            if closing != st.slot {
                return Err("The active slot changed while reading; try again.".into());
            }
        }
        st.names = if early { names } else { self.read_names().await };
        Ok(st)
    }

    pub async fn select(&self, slot: u8) -> Result<u8> {
        if !self.dev.slots.user.contains(&slot) {
            return Err("Not a writable USER slot.".into());
        }
        self.set_frame(SLOT, &[slot], self.dev.snowsky).await?;
        self.link.sleep(300).await;
        let got = self.retry(async || self.q(SLOT, &[]).await).await?[6];
        if got != slot {
            return Err(format!("The DAC reports slot {got}, not {slot}.").into());
        }
        Ok(got)
    }

    /// Read several USER slots. The DAC only reports its active slot, so each slot is selected in turn (the
    /// sound changes briefly), then the slot that was active before is selected again and checked.
    pub async fn read_slots(&self, slots: &[u8], progress: Progress<'_>) -> Result<Vec<(u8, String, State)>> {
        let before = self.read().await?;
        let result: Result<Vec<(u8, String, State)>> = async {
            let mut out = Vec::new();
            for (i, s) in slots.iter().enumerate() {
                progress(i, slots.len(), "");
                self.select(*s).await?;
                let st = self.retry(async || self.read_body(Some(*s)).await).await?;
                out.push((*s, before.names.get(s).cloned().unwrap_or_default(), st));
            }
            Ok(out)
        }
        .await;
        self.set_frame(SLOT, &[before.slot], self.dev.snowsky).await?;
        self.link.sleep(300).await;
        let got = self.retry(async || self.q(SLOT, &[]).await).await?[6];
        if got != before.slot {
            return Err(format!("Could not switch the DAC back to its original slot (it reports {got}, expected {}).", before.slot).into());
        }
        let out = result?;
        progress(slots.len(), slots.len(), "");
        Ok(out)
    }

    pub async fn rename(&self, slot: u8, name: &str) -> Result<String> {
        let s = &self.dev.slots;
        if s.names == SlotNames::None {
            return Err("This DAC does not store slot names.".into());
        }
        let clean = clean_name(name, s.name_length);
        if clean.is_empty() {
            return Err("Names can only use A–Z and 0–9.".into());
        }
        let mut data = vec![self.name_index(slot)];
        data.extend(clean.bytes());
        data.resize(1 + s.name_length, 0);
        self.set_frame(NAME, &data, false).await?;
        Ok(clean)
    }

    pub async fn write(&self, profile: &Profile, target: Option<u8>, progress: Progress<'_>) -> Result<WriteResult> {
        let dev = self.dev;
        let slot = target.unwrap_or(dev.slots.user[0]);
        let p = plan(dev, profile, slot)?;
        let total = 5 + p.bands.len();
        let step = Cell::new(0);
        let tick = |what: &str| {
            step.set(step.get() + 1);
            progress(step.get(), total, what)
        };
        let before = self.read().await?;
        tick("read");
        if dev.snowsky || before.slot != slot {
            self.select(slot).await?;
            tick("select slot");
        } else {
            tick("slot active");
        }
        self.set_frame(PREAMP, &pair(p.preamp10 as u16), false).await?;
        self.set_frame(COUNT, &[p.count], false).await?;
        self.link.sleep(100).await;
        tick("preamp");
        for b in &p.bands {
            let mut d = vec![b.index];
            d.extend(pair(b.gain10 as u16));
            d.extend(pair(b.freq));
            d.extend(pair(b.q100));
            d.push(b.kind);
            self.set_frame(BAND, &d, false).await?;
            tick(&format!("band {}", b.index + 1));
        }
        self.link.sleep(100).await;
        let save = self.codec.set(SAVE, &[slot]);
        let rid = self.rid();
        if dev.disconnect_on_save {
            // The DAC leaves the bus on SAVE, so a send that errors may still have landed; say so instead of
            // claiming success.
            if let Err(e) = self.link.send(rid, &save).await {
                return Err(format!("The save command may not have reached the DAC ({e}). Plug it back in, read it, and send again if it does not match.").into());
            }
            let mut warnings = p.warnings;
            warnings.push("The DAC disconnects after saving. Plug it back in and read it to verify.".into());
            return Ok(WriteResult { ok: true, pending: true, problems: vec![], warnings, state: None });
        }
        if dev.consume_echoes {
            // Silence (a timeout) is accepted; a send that failed is not.
            if let Err(e) = self.link.request(rid, &save, Box::new(move |id, d| id == rid && d.len() > 1 && d[0] == 0x00 && d[1] == 0xEE), 2500).await {
                if !e.is_timeout() {
                    return Err(e);
                }
            }
        } else {
            self.link.send(rid, &save).await?;
        }
        tick("save");
        self.link.sleep(dev.after_save_ms).await;
        let after = if dev.snowsky {
            let s = self.retry(async || self.q(SLOT, &[]).await).await?[6];
            if s != slot {
                return Err(format!("After saving, the DAC is on slot {s}, not {slot}.").into());
            }
            let mut a = self.retry(async || self.read_body(Some(s)).await).await?;
            a.names = before.names.clone();
            a
        } else {
            self.retry(async || self.read().await).await?
        };
        tick("verify");
        let ok = matches(&p, &after);
        Ok(WriteResult {
            ok,
            pending: false,
            problems: if ok { vec![] } else { vec!["values read back differ from what was sent".into()] },
            warnings: p.warnings,
            state: Some(after),
        })
    }
}
