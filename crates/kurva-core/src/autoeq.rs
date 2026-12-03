//! AutoEQ: fit the DAC's bands so measurement + EQ follows a target curve.

use crate::devices::Device;
use crate::dsp::{band_curve, log_grid, normalise, sample, Curve};
use crate::model::{Band, FilterType};
use crate::num::{clamp, js_round};

pub struct Options {
    pub bands: usize,
    pub max_boost: f64,
    pub fit_to: f64,
    pub shelves: bool,
}

impl Options {
    pub fn for_device(dev: &Device) -> Self {
        Options { bands: dev.bands, max_boost: 6f64.min(dev.gain.1), fit_to: 10000.0, shelves: true }
    }
}

pub struct Fit {
    pub bands: Vec<Band>,
    /// Remaining weighted RMS error in dB.
    pub rms: f64,
}

pub fn auto_eq(dev: &Device, measurement: &[(f64, f64)], target: &[(f64, f64)], opt: &Options) -> Fit {
    let n_bands = opt.bands.min(dev.bands);
    let grid = log_grid(192, 20.0, 20000.0);
    let m = normalise(measurement);
    let t = normalise(target);
    let err: Vec<f64> = grid.iter().map(|f| sample(&t, *f) - sample(&m, *f)).collect();
    let w: Vec<f64> = grid.iter().map(|f| (if *f <= opt.fit_to { 1.0 } else { 0.15 }) * (if *f < 25.0 { 0.5 } else { 1.0 })).collect();
    let form = dev.shelf_form;
    let clamp_band = |b: &mut Band| {
        let (qa, qb) = dev.q_range(b.kind);
        let pk = b.kind == FilterType::PK;
        b.freq = clamp(b.freq, 20f64.max(dev.freq.0), dev.freq.1.min(16000.0));
        b.gain = clamp(b.gain, dev.gain.0, dev.gain.1.min(opt.max_boost));
        b.q = clamp(b.q, qa.max(if pk { 0.3 } else { qa }), qb.min(if pk { 6.0 } else { qb }));
    };
    let mut bands: Vec<Band> = Vec::new();
    let mut curves: Vec<Vec<f64>> = Vec::new();
    let add = |mut b: Band, bands: &mut Vec<Band>, curves: &mut Vec<Vec<f64>>| {
        clamp_band(&mut b);
        curves.push(band_curve(&b, &grid, form));
        bands.push(b);
    };
    let mean = |a: f64, b: f64| {
        let (mut s, mut n) = (0.0, 0.0);
        for (i, f) in grid.iter().enumerate() {
            if *f >= a && *f <= b {
                s += err[i];
                n += 1.0;
            }
        }
        if n > 0.0 {
            s / n
        } else {
            0.0
        }
    };
    if opt.shelves && dev.has_type(FilterType::LS) && n_bands >= 3 {
        add(Band::new(FilterType::LS, 105.0, mean(20.0, 90.0), 0.7f64.min(dev.q_range(FilterType::LS).1)), &mut bands, &mut curves);
    }
    if opt.shelves && dev.has_type(FilterType::HS) && n_bands >= 4 {
        add(Band::new(FilterType::HS, 10000.0, mean(9000.0, 15000.0) * 0.5, 0.7f64.min(dev.q_range(FilterType::HS).1)), &mut bands, &mut curves);
    }

    while bands.len() < n_bands {
        let r: Vec<f64> = (0..grid.len()).map(|i| err[i] - curves.iter().map(|c| c[i]).sum::<f64>()).collect();
        let sm: Vec<f64> = (0..r.len())
            .map(|i| {
                let lo = i.saturating_sub(3);
                let hi = (i + 3).min(r.len() - 1);
                r[lo..=hi].iter().sum::<f64>() / (hi - lo + 1) as f64
            })
            .collect();
        let (mut best, mut bv) = (None, 0.0);
        for (i, f) in grid.iter().enumerate() {
            if *f < 30.0 || *f > opt.fit_to {
                continue;
            }
            let v = sm[i].abs() * w[i];
            if v > bv {
                bv = v;
                best = Some(i);
            }
        }
        let Some(best) = best else { break };
        if bv < 0.25 {
            break;
        }
        add(Band::new(FilterType::PK, grid[best], sm[best], 1.4), &mut bands, &mut curves);
    }

    let cost = |curves: &[Vec<f64>]| {
        let mut s = 0.0;
        for i in 0..grid.len() {
            let mut e = err[i];
            for c in curves {
                e -= c[i];
            }
            s += w[i] * e * e;
        }
        s
    };
    let mut base = cost(&curves);
    let steps = [0.12, 0.6, 0.18]; // log2 freq, dB, log2 q
    for round in 0..50 {
        let mut improved = false;
        let scale = if round < 20 {
            1.0
        } else if round < 35 {
            0.5
        } else {
            0.25
        };
        for j in 0..bands.len() {
            for p in 0..3 {
                if p == 2 && bands[j].kind != FilterType::PK && round < 10 {
                    continue;
                }
                for dir in [1.0, -1.0] {
                    let old = bands[j].clone();
                    let b = &mut bands[j];
                    match p {
                        0 => b.freq *= 2f64.powf(dir * steps[0] * scale),
                        1 => b.gain += dir * steps[1] * scale,
                        _ => b.q *= 2f64.powf(dir * steps[2] * scale),
                    }
                    clamp_band(b);
                    let new_curve = band_curve(b, &grid, form);
                    let old_curve = std::mem::replace(&mut curves[j], new_curve);
                    let c = cost(&curves);
                    if c < base - 1e-6 {
                        base = c;
                        improved = true;
                        break;
                    }
                    bands[j] = old;
                    curves[j] = old_curve;
                }
            }
        }
        if !improved && scale == 0.25 {
            break;
        }
    }
    let mut out: Vec<Band> = bands
        .iter()
        .map(|b| Band::new(b.kind, js_round(b.freq), js_round(b.gain * 10.0) / 10.0, js_round(b.q * 100.0) / 100.0))
        .filter(|b| b.gain.abs() >= 0.2)
        .collect();
    out.sort_by(|a, b| a.freq.total_cmp(&b.freq));
    let rms = (base / w.iter().sum::<f64>()).sqrt();
    Fit { bands: out, rms }
}

/// Built-in parametric target (no third-party data): a tilt in dB/octave around 1 kHz plus a bass shelf.
pub fn make_target(bass_db: f64, tilt_db_per_oct: f64) -> Curve {
    let mut pts = Vec::new();
    let mut f = 20.0f64;
    while f <= 20000.0 {
        let mut v = tilt_db_per_oct * (f / 1000.0).log2();
        if bass_db != 0.0 {
            v += bass_db / (1.0 + (f / 105.0).powi(2)); // gentle 2nd-order style shelf at 105 Hz
        }
        pts.push((f, v));
        f *= 1.03;
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::by_id;
    #[test]
    fn brings_a_synthetic_measurement_close_to_the_target() {
        let d = by_id("crinear-protocol-max").unwrap();
        let target = make_target(6.0, -0.6);
        let meas: Curve = target
            .iter()
            .map(|(f, v)| {
                let f = *f;
                (
                    f,
                    v + 5.0 * (-((f / 3000.0).log2().powi(2)) / 0.2).exp() - 4.0 / (1.0 + (f / 120.0).powi(2))
                        + 3.0 * (-((f / 8000.0).log2().powi(2)) / 0.05).exp(),
                )
            })
            .collect();
        let mut o = Options::for_device(d);
        o.max_boost = 6.0;
        let r = auto_eq(d, &meas, &target, &o);
        assert!(r.rms < 1.0, "rms {}", r.rms);
        assert!(r.bands.len() <= d.bands);
    }
}
