//! DAC catalog. Values come from Contour's device records (devices/*.json, Apache-2.0,
//! github.com/Chronosauros/contour), which build on devicePEQ (0BSD, Jerome O'Flaherty).
//! Every DAC here keeps its EQ inside the dongle, so it plays on any phone or PC it is plugged into.

use crate::model::{FilterType, Profile};
use std::sync::OnceLock;
use FilterType::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    WalkPlay,
    Fiio,
    /// Moondrop gen 1 (`gen1`): write only in the browser.
    MoondropGen1,
}

/// How a shelf's Q is turned into a filter (see `dsp::biquad`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfForm {
    /// alpha = sin(w0)/(2Q): the DAC builds the shelf from its registers.
    Q,
    /// slope S = Q: the DAC plays the coefficients (Protocol Micro).
    Slope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteSeq {
    DevicePeq,
    Trn,
    Tp65,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotNames {
    None,
    /// Names addressed by position in the sorted USER list.
    Index,
    /// Names addressed by slot number.
    Slot,
}

#[derive(Clone, Debug)]
pub struct Preamp {
    pub min: f64,
    pub max: f64,
    pub whole: bool,
    pub offset: f64,
    pub writable: bool,
}

#[derive(Clone, Debug)]
pub struct Slots {
    pub user: Vec<u8>,
    pub labels: Vec<(u8, &'static str)>,
    pub bypass: Option<u8>,
    pub picker: bool,
    pub names: SlotNames,
    pub name_length: usize,
}

impl Slots {
    pub fn label(&self, slot: u8) -> String {
        self.labels.iter().find(|(s, _)| *s == slot).map(|(_, l)| l.to_string()).unwrap_or_else(|| format!("Slot {slot}"))
    }
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: &'static str,
    pub name: &'static str,
    pub family: Family,
    pub vid: u16,
    pub pid: u16,
    pub alt_pids: &'static [u16],
    pub product_names: &'static [&'static str],
    pub report_id: u8,
    pub bands: usize,
    pub gain: (f64, f64),
    pub freq: (f64, f64),
    pub q_reg: (f64, f64),
    /// Supported filter types and their register codes, in catalog order.
    pub types: &'static [(FilterType, u8)],
    pub shelf_q_scale: f64,
    pub peak_q_scale: f64,
    pub shelf_form: ShelfForm,
    pub preamp: Preamp,
    pub slots: Slots,
    pub note: Option<&'static str>,
    pub note_android_only: bool,
    pub experimental: bool,
    // WalkPlay
    pub coef_rate: f64,
    pub wrap_q30: bool,
    pub write_seq: WriteSeq,
    pub band_len: u8,
    pub hs_as_ls: bool,
    pub flat: Vec<(f64, f64)>,
    // FiiO
    pub fixed_band_count: bool,
    pub consume_echoes: bool,
    pub checksum: bool,
    pub snowsky: bool,
    pub needs_audio_stream: bool,
    pub write_gap_ms: u32,
    pub after_save_ms: u32,
    pub disconnect_on_save: bool,
    pub bypass_preamp_answers_as_count: bool,
}

impl Device {
    pub fn has_type(&self, t: FilterType) -> bool {
        self.types.iter().any(|(x, _)| *x == t)
    }
    pub fn type_code(&self, t: FilterType) -> Option<u8> {
        self.types.iter().find(|(x, _)| *x == t).map(|(_, c)| *c)
    }
    pub fn q_scale(&self, t: FilterType) -> f64 {
        if t.is_shelf() {
            self.shelf_q_scale
        } else if t == PK {
            self.peak_q_scale
        } else {
            1.0
        }
    }
    /// Intended-domain Q range of a band type (register range / the DAC's measured Q scale).
    pub fn q_range(&self, t: FilterType) -> (f64, f64) {
        let s = self.q_scale(t);
        ((self.q_reg.0 / s * 1000.0).ceil() / 1000.0, (self.q_reg.1 / s * 1000.0).floor() / 1000.0)
    }
    pub fn slot_label(&self, slot: u8) -> String {
        self.slots.label(slot)
    }
    /// One-line summary of the DAC's limits.
    pub fn limits_text(&self) -> String {
        let types: Vec<&str> = self.types.iter().map(|(t, _)| t.label()).collect();
        let pre = if self.preamp.writable {
            format!("{} to {} dB{}", self.preamp.min, self.preamp.max, if self.preamp.whole { ", whole dB" } else { "" })
        } else {
            "fixed".into()
        };
        format!("{} bands · {} · gain {} to +{} dB · preamp {}", self.bands, types.join(", "), self.gain.0, self.gain.1, pre)
    }
}

const WP_TYPES_FULL: &[(FilterType, u8)] = &[(PK, 2), (LS, 1), (HS, 3), (LP, 4), (HP, 5)];
const WP_TYPES_MICRO: &[(FilterType, u8)] = &[(PK, 2), (LS, 1), (HS, 1), (LP, 4), (HP, 5)];
const WP_TYPES_SHELVES: &[(FilterType, u8)] = &[(PK, 2), (LS, 1), (HS, 3)];
const FI_TYPES_ALL: &[(FilterType, u8)] = &[(PK, 0), (LS, 1), (HS, 2), (BP, 3), (LP, 4), (HP, 5), (AP, 6)];
const FI_TYPES_BASIC: &[(FilterType, u8)] = &[(PK, 0), (LS, 1), (HS, 2), (LP, 4), (HP, 5)];
const FIIO_LABELS: [(u8, &str); 7] = [(0, "Jazz"), (1, "Pop"), (2, "Rock"), (3, "Dance"), (4, "R&B"), (5, "Classic"), (6, "Hip-hop")];

fn walkplay(id: &'static str, name: &'static str, pid: u16, bands: usize, gain: f64, types: &'static [(FilterType, u8)]) -> Device {
    let flat: Vec<(f64, f64)> = if bands == 8 {
        [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0].iter().map(|f| (*f, 0.75)).collect()
    } else {
        [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0].iter().map(|f| (*f, 182.0 / 256.0)).collect()
    };
    Device {
        id,
        name,
        family: Family::WalkPlay,
        vid: 0x3302,
        pid,
        alt_pids: &[],
        product_names: &[],
        report_id: 0x4B,
        bands,
        gain: (-gain, gain),
        freq: (20.0, 20000.0),
        q_reg: (0.1, 10.0),
        types,
        shelf_q_scale: 1.0,
        peak_q_scale: 1.0,
        shelf_form: ShelfForm::Q,
        preamp: Preamp { min: -30.0, max: 0.0, whole: true, offset: 0.0, writable: true },
        slots: Slots { user: vec![0], labels: vec![(0, "Custom")], bypass: None, picker: false, names: SlotNames::None, name_length: 0 },
        note: None,
        note_android_only: false,
        experimental: false,
        coef_rate: 96000.0,
        wrap_q30: false,
        write_seq: WriteSeq::DevicePeq,
        band_len: 0x18,
        hs_as_ls: false,
        flat,
        fixed_band_count: false,
        consume_echoes: false,
        checksum: false,
        snowsky: false,
        needs_audio_stream: false,
        write_gap_ms: 0,
        after_save_ms: 0,
        disconnect_on_save: false,
        bypass_preamp_answers_as_count: false,
    }
}

fn fiio(id: &'static str, name: &'static str, pid: u16, gain: (f64, f64), types: &'static [(FilterType, u8)], preamp: Preamp, slots: Slots) -> Device {
    Device {
        id,
        name,
        family: Family::Fiio,
        vid: 0x2972,
        pid,
        alt_pids: &[],
        product_names: &[],
        report_id: 7,
        bands: 10,
        gain,
        freq: (20.0, 20000.0),
        q_reg: (0.1, 10.0),
        types,
        shelf_q_scale: 1.0,
        peak_q_scale: 1.0,
        shelf_form: ShelfForm::Q,
        preamp,
        slots,
        note: None,
        note_android_only: false,
        experimental: false,
        coef_rate: 96000.0,
        wrap_q30: false,
        write_seq: WriteSeq::DevicePeq,
        band_len: 0x18,
        hs_as_ls: false,
        flat: vec![],
        fixed_band_count: true,
        consume_echoes: false,
        checksum: false,
        snowsky: false,
        needs_audio_stream: false,
        write_gap_ms: 0,
        after_save_ms: 800,
        disconnect_on_save: false,
        bypass_preamp_answers_as_count: false,
    }
}

fn labels(extra: &[(u8, &'static str)]) -> Vec<(u8, &'static str)> {
    let mut v: Vec<(u8, &'static str)> = FIIO_LABELS.to_vec();
    for (k, l) in extra {
        v.retain(|(x, _)| x != k);
        v.push((*k, *l));
    }
    v
}

fn user_slots(user: Vec<u8>, extra: &[(u8, &'static str)], bypass: u8, names: SlotNames, name_length: usize) -> Slots {
    Slots { user, labels: labels(extra), bypass: Some(bypass), picker: true, names, name_length }
}

fn pre(min: f64, max: f64, whole: bool, offset: f64) -> Preamp {
    Preamp { min, max, whole, offset, writable: true }
}

fn build() -> Vec<Device> {
    let sqrt2 = std::f64::consts::SQRT_2;
    let snowsky_slots = || {
        user_slots(vec![160, 161, 162], &[(160, "USER1"), (161, "USER2"), (162, "USER3"), (240, "Close EQ")], 240, SlotNames::Slot, 8)
    };
    let mut out = Vec::new();

    let mut d = walkplay("crinear-protocol-micro", "CrinEar Protocol Micro", 0xC20F, 8, 10.0, WP_TYPES_MICRO);
    d.hs_as_ls = true;
    d.shelf_form = ShelfForm::Slope;
    d.coef_rate = 93750.0;
    d.note = Some("High shelf is sent as an inverted low shelf plus preamp (as Contour does).");
    out.push(d);

    let mut d = walkplay("crinear-protocol-max", "CrinEar Protocol Max", 0x43CC, 10, 12.0, WP_TYPES_FULL);
    d.shelf_q_scale = sqrt2;
    d.wrap_q30 = true;
    out.push(d);

    let mut d = walkplay("trn-black-pearl", "TRN Black Pearl", 0x43E8, 10, 10.0, WP_TYPES_SHELVES);
    d.product_names = &["TE-C"];
    d.shelf_q_scale = sqrt2;
    d.write_seq = WriteSeq::Trn;
    d.band_len = 0x21;
    d.note = Some("Only detected while headphones are plugged in.");
    out.push(d);

    out.push(walkplay("tanchjim-space-ii", "TANCHJIM SPACE II", 0x4381, 10, 12.0, WP_TYPES_FULL));

    let mut d = walkplay("epz-tp65", "EPZ TP65", 0x4325, 10, 10.0, WP_TYPES_SHELVES);
    d.write_seq = WriteSeq::Tp65;
    d.preamp = Preamp { min: 0.0, max: 0.0, whole: true, offset: 0.0, writable: false };
    d.note = Some("Preamp is not written (only bands + RAM apply are proven on this unit).");
    d.experimental = true;
    out.push(d);

    let mut d = walkplay("moondrop-echo-a", "Moondrop Echo-A", 0x12C5, 8, 10.0, WP_TYPES_MICRO);
    d.hs_as_ls = true;
    d.shelf_form = ShelfForm::Slope;
    d.coef_rate = 93750.0;
    d.experimental = true;
    out.push(d);

    // Moondrop gen 1. USB ID from devicePEQ (tests/handlers/conexant_moondrop_echob_capture.test.js); protocol and
    // limits from Contour's DUSK-SP record and FreeDSP-Studio. Not yet confirmed on an ECHO-B.
    let mut d = walkplay("moondrop-echo-b", "Moondrop ECHO-B", 0x149B, 9, 12.0, &[(PK, 0), (LS, 1), (HS, 2)]);
    d.family = Family::MoondropGen1;
    d.vid = 0x35D8;
    d.report_id = 0x01;
    d.q_reg = (0.2, 10.0);
    d.shelf_form = ShelfForm::Slope;
    d.preamp = Preamp { min: -12.0, max: 0.0, whole: false, offset: 0.0, writable: true };
    d.flat = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0].iter().map(|f| (*f, 1.0)).collect();
    d.disconnect_on_save = true;
    d.note = Some("Write only: the browser cannot read this cable, so sends are not verified. It restarts after each save.");
    d.experimental = true;
    out.push(d);

    let mut d = fiio(
        "fiio-ka15",
        "FiiO KA15",
        0x0104,
        (-12.0, 12.0),
        FI_TYPES_ALL,
        pre(-24.0, 0.0, true, 12.0),
        user_slots(vec![7, 8, 9], &[(7, "USER1"), (8, "USER2"), (9, "USER3"), (10, "Close EQ")], 10, SlotNames::Index, 7),
    );
    d.alt_pids = &[0x0103];
    d.product_names = &["FIIO KA15"];
    d.shelf_q_scale = sqrt2;
    d.consume_echoes = true;
    d.checksum = true;
    d.needs_audio_stream = true;
    d.after_save_ms = 2000;
    d.note = Some("On Android the KA15 only answers while audio streams (the app plays silence automatically).");
    d.note_android_only = true;
    out.push(d);

    let k13_user: Vec<u8> = (160..=169).collect();
    let mut k13_labels: Vec<(u8, &'static str)> = vec![(8, "Retro"), (9, "sDamp-1"), (10, "sDamp-2"), (240, "BYPASS")];
    const USER_N: [&str; 10] = ["USER1", "USER2", "USER3", "USER4", "USER5", "USER6", "USER7", "USER8", "USER9", "USER10"];
    for (i, s) in k13_user.iter().enumerate() {
        k13_labels.push((*s, USER_N[i]));
    }
    let mut d = fiio(
        "fiio-k13-r2r",
        "FiiO K13 R2R",
        0x0120,
        (-24.0, 12.0),
        FI_TYPES_ALL,
        pre(-24.0, 12.0, false, 0.0),
        user_slots(k13_user, &k13_labels, 240, SlotNames::None, 0),
    );
    d.peak_q_scale = sqrt2;
    d.write_gap_ms = 300;
    out.push(d);

    let mut d = fiio("snowsky-melody", "SnowSky Melody", 0x0126, (-12.0, 12.0), FI_TYPES_ALL, pre(-24.0, 0.0, true, 12.0), snowsky_slots());
    d.shelf_q_scale = sqrt2;
    d.consume_echoes = true;
    d.snowsky = true;
    out.push(d);

    let mut d = fiio("snowsky-tiny-a", "SnowSky Tiny A", 0x0147, (-12.0, 12.0), FI_TYPES_ALL, pre(-12.0, 12.0, true, 0.0), snowsky_slots());
    d.shelf_q_scale = sqrt2;
    d.consume_echoes = true;
    d.snowsky = true;
    out.push(d);

    let mut d = fiio("fiio-jiezi", "FiiO JadeAudio JIEZI", 0x0151, (-12.0, 12.0), FI_TYPES_ALL, pre(-12.0, 12.0, true, 0.0), snowsky_slots());
    d.shelf_q_scale = sqrt2;
    d.consume_echoes = true;
    d.snowsky = true;
    out.push(d);

    let mut d = fiio(
        "snowsky-retro-nano",
        "SnowSky RETRO NANO",
        0x4007,
        (-12.0, 12.0),
        FI_TYPES_BASIC,
        pre(-12.0, 12.0, true, 0.0),
        user_slots(
            vec![160, 161, 162],
            &[(8, "Retro"), (9, "sDamp-1"), (10, "sDamp-2"), (11, "Close EQ"), (160, "USER1"), (161, "USER2"), (162, "USER3")],
            11,
            SlotNames::None,
            0,
        ),
    );
    d.vid = 0x0A12;
    d.q_reg = (0.25, 8.0);
    d.write_gap_ms = 150;
    d.bypass_preamp_answers_as_count = true;
    out.push(d);

    let mut d = fiio(
        "fiio-ja11",
        "FiiO JadeAudio JA11",
        0x0102,
        (-12.0, 12.0),
        FI_TYPES_BASIC,
        pre(-24.0, 0.0, false, 12.0),
        Slots {
            user: vec![3],
            labels: vec![(0, "Vocal"), (1, "Classic"), (2, "Bass"), (3, "USER1"), (4, "Close EQ")],
            bypass: Some(4),
            picker: false,
            names: SlotNames::None,
            name_length: 0,
        },
    );
    d.report_id = 2;
    d.bands = 5;
    d.write_gap_ms = 200;
    d.disconnect_on_save = true;
    d.note = Some("The JA11 drops off USB after saving; plug it back in and read the DAC to verify.");
    out.push(d);
    out
}

/// Every supported DAC, in display order.
pub fn devices() -> &'static [Device] {
    static D: OnceLock<Vec<Device>> = OnceLock::new();
    D.get_or_init(build)
}

pub fn by_id(id: &str) -> Option<&'static Device> {
    devices().iter().find(|d| d.id == id)
}

/// The catalog entry for a USB device (several entries can share an ID; the product name decides).
pub fn find(vid: u16, pid: u16, product_name: Option<&str>) -> Option<&'static Device> {
    let hits: Vec<&Device> = devices().iter().filter(|d| d.vid == vid && (d.pid == pid || d.alt_pids.contains(&pid))).collect();
    if hits.len() <= 1 {
        let d = *hits.first()?;
        if d.alt_pids.contains(&pid) && !d.product_names.is_empty() {
            if let Some(n) = product_name {
                if !n.is_empty() && !d.product_names.contains(&n) {
                    return None;
                }
            }
        }
        return Some(d);
    }
    hits.iter().find(|d| product_name.is_some_and(|n| d.product_names.contains(&n))).copied().or(Some(hits[0]))
}

/// (vendorId, productId) pairs for the WebHID chooser.
pub fn hid_filters() -> Vec<(u16, u16)> {
    let mut f = Vec::new();
    for d in devices() {
        f.push((d.vid, d.pid));
        for p in d.alt_pids {
            f.push((d.vid, *p));
        }
    }
    f
}

/// Problems that would stop a send of `profile` to `dev` (empty = OK).
pub fn profile_issues(dev: &Device, profile: &Profile) -> Vec<String> {
    let mut out = Vec::new();
    let bands: Vec<_> = profile.active_bands().collect();
    if bands.len() > dev.bands {
        out.push(format!("{} has {} bands; this profile uses {}.", dev.name, dev.bands, bands.len()));
    }
    for (i, b) in bands.iter().enumerate() {
        let n = format!("Band {}", i + 1);
        if !dev.has_type(b.kind) {
            out.push(format!("{n}: {} is not supported by {}.", b.kind.label(), dev.name));
        }
        // NaN compares false against every limit below, so catch non-numbers (e.g. from an imported file) first.
        if !(b.freq.is_finite() && b.gain.is_finite() && b.q.is_finite()) {
            out.push(format!("{n}: frequency, gain or Q is not a number."));
            continue;
        }
        if b.freq < dev.freq.0 || b.freq > dev.freq.1 {
            out.push(format!("{n}: frequency outside {}–{} Hz.", dev.freq.0, dev.freq.1));
        }
        if !b.kind.is_pass() && (b.gain < dev.gain.0 || b.gain > dev.gain.1) {
            out.push(format!("{n}: gain outside {} to +{} dB.", dev.gain.0, dev.gain.1));
        }
        let (qa, qb) = dev.q_range(b.kind);
        if b.q < qa - 1e-9 || b.q > qb + 1e-9 {
            out.push(format!("{n}: Q outside {qa}–{qb}."));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog() {
        assert_eq!(devices().len(), 14);
        assert_eq!(find(0x35D8, 0x149B, None).unwrap().id, "moondrop-echo-b");
        assert_eq!(find(0x2972, 0x0103, Some("FIIO KA15")).unwrap().id, "fiio-ka15");
        assert!(find(0x2972, 0x0103, Some("Other")).is_none());
        assert_eq!(find(0x3302, 0x43E8, None).unwrap().id, "trn-black-pearl");
        let max = by_id("crinear-protocol-max").unwrap();
        assert_eq!(max.q_range(LS), (0.071, 7.071));
        assert_eq!(by_id("fiio-k13-r2r").unwrap().slot_label(165), "USER6");
        assert_eq!(by_id("fiio-ka15").unwrap().slot_label(3), "Dance");
    }
}
