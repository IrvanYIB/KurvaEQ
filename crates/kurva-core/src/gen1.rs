//! Moondrop "gen 1" cables (Moondrop ECHO-B; the same protocol as the DUSK-SP, MAY and FreeDSP). Ported from
//! Contour's MoondropGen1Codec.kt (Apache-2.0), itself from FreeDSP-Studio's tools/app/src/dsp.rs (MIT,
//! (c) 2026 EffectiveEquivalent). Contour verified this framing on a DUSK-SP; devicePEQ lists the ECHO-B as the
//! same protocol, but nobody has confirmed it on an ECHO-B yet, so the device is marked experimental.
//!
//! WRITE ONLY. The cable answers on the control pipe (GET_REPORT), which WebHID cannot issue, so nothing is read
//! back: a send cannot be verified. A frame is report 0x01, 61 data bytes: `00 0d 00 CMD FLAG 00 23 2d b3`, then
//! int32 little-endian dwords, zero padding. Each band is a meta record (a label: integer Hz, Q x 256, type,
//! whole-dB gain) plus one biquad per sample rate (b0 b1 b2 -a1 -a2 over a0, x 2^22), which is what plays.
//! The commit (`dc 00 [ff]`) stores the bank to flash and restarts the cable.

use crate::devices::{Device, ShelfForm};
use crate::dsp::{biquad, effective_preamp};
use crate::link::{Link, Progress, Result};
use crate::model::{FilterType, Profile};

pub const REPORT_ID: u8 = 0x01;
pub const PAYLOAD: usize = 61;
const CMD_PRESET: u8 = 0x5A;
const CMD_WRITE: u8 = 0xDC;
const COMMIT: i32 = 0xFF;
/// (frame code, sample rate) of the five coefficient sets.
const RATES: [(i32, f64); 5] = [(4, 44100.0), (5, 48000.0), (6, 96000.0), (7, 192000.0), (8, 384000.0)];
const SCALE: f64 = 4_194_304.0; // 2^22

pub fn frame(cmd: u8, flag: u8, dwords: &[i32]) -> Vec<u8> {
    let mut d = vec![0u8; PAYLOAD];
    d[..9].copy_from_slice(&[0x00, 0x0D, 0x00, cmd, flag, 0x00, 0x23, 0x2D, 0xB3]);
    for (i, v) in dwords.iter().enumerate() {
        d[9 + i * 4..13 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    d
}

/// Switch the cable to its Custom EQ (index 0). RAM only: no commit, so it does not restart the cable.
pub fn select_custom() -> Vec<u8> {
    frame(CMD_PRESET, 0, &[CMD_PRESET as i32, 0])
}

/// One band as it is written: the meta record and the five coefficient sets.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanBand {
    pub index: i32,
    pub freq: i32,
    pub q256: i32,
    pub kind: i32,
    pub gain_db: i32,
    pub coefs: [[i32; 5]; 5],
}

pub struct Plan {
    pub bands: Vec<PlanBand>,
    pub preamp: f64,
}

fn coefs(kind: FilterType, freq: f64, gain: f64, q: f64, fs: f64, scale: f64) -> Result<[i32; 5]> {
    let [b0, b1, b2, a1, a2] = biquad(kind, freq, gain, q, fs, ShelfForm::Slope);
    let mut out = [0i32; 5];
    for (i, x) in [b0 * scale, b1 * scale, b2 * scale, -a1, -a2].iter().enumerate() {
        let v = (x * SCALE).round(); // half away from zero, as FreeDSP-Studio
        if !v.is_finite() || v.abs() >= i32::MAX as f64 {
            return Err(format!("The {freq} Hz filter overflows the cable's coefficient range.").into());
        }
        out[i] = v as i32;
    }
    Ok(out)
}

/// Profile -> the nine bands of the Custom bank. Unused positions are 0 dB peaks at `dev.flat`. There is no
/// preamp register, so the preamp is folded into the numerator of the last band (as FreeDSP-Studio does).
pub fn plan(dev: &Device, profile: &Profile) -> Result<Plan> {
    let active: Vec<_> = profile.active_bands().collect();
    if active.len() > dev.bands {
        return Err(format!("{} takes at most {} bands.", dev.name, dev.bands).into());
    }
    let pre = effective_preamp(profile, dev.shelf_form).clamp(dev.preamp.min, dev.preamp.max);
    let mut bands = Vec::new();
    for i in 0..dev.bands {
        let (kind, freq, gain, q) = match active.get(i) {
            Some(b) => (b.kind, b.freq, b.eff_gain(), b.q),
            None => (FilterType::PK, dev.flat[i].0, 0.0, dev.flat[i].1),
        };
        let code = dev.type_code(kind).ok_or_else(|| format!("Band {}: {} is not supported by {}.", i + 1, kind.label(), dev.name))?;
        // The slope-form shelf has no real response above a Q that falls with the gain (about 5 at 12 dB).
        let a = 10f64.powf(gain / 40.0);
        if kind.is_shelf() && (a + 1.0 / a) * (1.0 / q - 1.0) + 2.0 < 0.0 {
            return Err(format!("Band {}: shelf Q {q} is too high for {gain} dB on {}.", i + 1, dev.name).into());
        }
        let scale = if i == dev.bands - 1 { 10f64.powf(pre / 20.0) } else { 1.0 };
        let mut c = [[0i32; 5]; 5];
        for (r, (_, fs)) in RATES.iter().enumerate() {
            c[r] = coefs(kind, freq, gain, q, *fs, scale)?;
        }
        bands.push(PlanBand {
            index: i as i32 + 1,
            freq: freq.round() as i32,
            q256: (q * 256.0).round() as i32,
            kind: code as i32,
            gain_db: gain.round() as i32,
            coefs: c,
        });
    }
    Ok(Plan { bands, preamp: pre })
}

/// The whole send: select the Custom EQ, nine meta records, 45 coefficient sets, the commit (56 frames).
pub fn write_steps(p: &Plan) -> Vec<(Vec<u8>, u32)> {
    let mut steps = vec![(select_custom(), 6)];
    for b in &p.bands {
        let g = if b.gain_db < 0 { 0x1000000 + b.gain_db } else { b.gain_db }; // int24 two's complement
        steps.push((frame(CMD_WRITE, 0, &[0, b.index, b.freq, b.q256, b.kind, g]), 6));
    }
    for b in &p.bands {
        for (r, (code, _)) in RATES.iter().enumerate() {
            let c = b.coefs[r];
            steps.push((frame(CMD_WRITE, 0, &[*code, b.index, 3, c[0], c[1], c[2], c[3], c[4]]), 6));
        }
    }
    steps.push((frame(CMD_WRITE, 0, &[COMMIT]), 10));
    steps
}

pub struct Session<L: Link> {
    pub dev: &'static Device,
    pub link: L,
}

impl<L: Link> Session<L> {
    pub fn new(dev: &'static Device, link: L) -> Self {
        Session { dev, link }
    }

    /// Put the cable on its Custom EQ (after a plug-in or the restart that ends a send it may play a firmware preset).
    pub async fn select_custom(&self) -> Result<()> {
        self.link.send(REPORT_ID, &select_custom()).await
    }

    /// Send the profile and commit. Returns warnings; nothing can be verified (see the module docs).
    pub async fn write(&self, profile: &Profile, progress: Progress<'_>) -> Result<Vec<String>> {
        let p = plan(self.dev, profile)?;
        let steps = write_steps(&p);
        for (i, (data, wait)) in steps.iter().enumerate() {
            self.link.send(REPORT_ID, data).await?;
            progress(i + 1, steps.len(), "write");
            self.link.sleep(*wait).await;
        }
        Ok(vec![format!(
            "Sent, not verified (this cable cannot be read in the browser). The {} restarts to save, then KurvaEQ switches it to the Custom EQ.",
            self.dev.name
        )])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::by_id;
    use crate::model::{Band, FilterType::*};

    fn coef_frame(steps: &[(Vec<u8>, u32)], band: usize, rate: usize) -> Vec<i32> {
        let d = &steps[10 + (band - 1) * 5 + rate].0;
        (0..8).map(|k| i32::from_le_bytes(d[9 + k * 4..13 + k * 4].try_into().unwrap())).collect()
    }

    #[test]
    fn frames_and_coefficients_match_contours_dusk_sp_vectors() {
        let dev = by_id("moondrop-echo-b").unwrap();
        let mut p = Profile::new("t");
        p.bands = vec![Band::new(PK, 1000.0, 3.5, 1.41), Band::new(LS, 105.0, -4.5, 0.7), Band::new(HS, 8000.0, 6.0, 1.0)];
        p.preamp_mode = crate::model::PreampMode::Manual;
        p.preamp = 0.0;
        let pl = plan(dev, &p).unwrap();
        assert_eq!((pl.bands[0].freq, pl.bands[0].q256, pl.bands[0].kind, pl.bands[0].gain_db), (1000, 361, 0, 4));
        assert_eq!((pl.bands[1].freq, pl.bands[1].q256, pl.bands[1].kind, pl.bands[1].gain_db), (105, 179, 1, -5));
        let s = write_steps(&pl);
        assert_eq!(s.len(), 56);
        // Literal vectors from Contour's MoondropGen1Test (an independent port of FreeDSP-Studio's compute_biquad).
        assert_eq!(coef_frame(&s, 1, 0), [4, 1, 3, 4276595, -7975311, 3780354, 7975311, -3862644]);
        assert_eq!(coef_frame(&s, 1, 4), [8, 1, 3, 4204130, -8347889, 4144876, 8347889, -4154702]);
        assert_eq!(coef_frame(&s, 2, 0), [4, 2, 3, 4180536, -8268051, 4088229, 8267809, -4074703]);
        assert_eq!(coef_frame(&s, 3, 1), [5, 3, 3, 6592063, -5238182, 1881950, 1818273, -859799]);
        assert_eq!(coef_frame(&s, 3, 4), [8, 3, 3, 8104824, -14948997, 6935380, 7469499, -3366401]);
        let hex = |d: &[u8]| crate::hid::spaced_hex(&d[..14]);
        assert_eq!(hex(&s[0].0), "00 0d 00 5a 00 00 23 2d b3 5a 00 00 00 00");
        assert_eq!(hex(&s[2].0), "00 0d 00 dc 00 00 23 2d b3 00 00 00 00 02"); // band 2 meta record
        assert_eq!(&s[2].0[29..33], &[0xFB, 0xFF, 0xFF, 0x00]); // -5 dB as int24
        assert_eq!(hex(&s[55].0), "00 0d 00 dc 00 00 23 2d b3 ff 00 00 00 00");
    }

    #[test]
    fn preamp_is_folded_into_the_last_band_and_bad_shelves_are_refused() {
        let dev = by_id("moondrop-echo-b").unwrap();
        let mut p = Profile::new("t");
        p.bands = vec![Band::new(PK, 1000.0, 6.0, 1.0)];
        p.preamp_mode = crate::model::PreampMode::Manual;
        p.preamp = -6.0;
        let pl = plan(dev, &p).unwrap();
        let last = &pl.bands[8];
        assert_eq!(last.gain_db, 0);
        let k = 10f64.powf(-6.0 / 20.0);
        assert!((last.coefs[0][0] as f64 / SCALE - k).abs() < 1e-6, "b0 of a 0 dB peak is 1, scaled by the preamp");
        p.bands = vec![Band::new(LS, 100.0, 12.0, 8.0)];
        assert!(plan(dev, &p).is_err());
    }
}
