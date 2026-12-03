//! Display DSP: RBJ cookbook biquads evaluated on a log frequency grid.

use crate::devices::ShelfForm;
use crate::model::{Band, FilterType, PreampMode, Profile};
use std::f64::consts::PI;

pub const DISPLAY_FS: f64 = 96000.0;

/// Normalised biquad [b0, b1, b2, a1, a2].
pub type Coefs = [f64; 5];

pub fn biquad(kind: FilterType, freq: f64, gain: f64, q: f64, fs: f64, form: ShelfForm) -> Coefs {
    let a = 10f64.powf(gain / 40.0);
    let w0 = 2.0 * PI * freq / fs;
    let (s, c) = w0.sin_cos();
    let alpha = s / (2.0 * q);
    let (b0, b1, b2, a0, a1, a2);
    match kind {
        FilterType::LS | FilterType::HS => {
            let k = match form {
                ShelfForm::Slope => {
                    let r = (a + 1.0 / a) * (1.0 / q - 1.0) + 2.0;
                    2.0 * a.sqrt() * (s / 2.0) * r.max(0.0).sqrt()
                }
                ShelfForm::Q => 2.0 * a.sqrt() * alpha,
            };
            if kind == FilterType::LS {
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
        }
        FilterType::LP => {
            b0 = (1.0 - c) / 2.0;
            b1 = 1.0 - c;
            b2 = (1.0 - c) / 2.0;
            a0 = 1.0 + alpha;
            a1 = -2.0 * c;
            a2 = 1.0 - alpha;
        }
        FilterType::HP => {
            b0 = (1.0 + c) / 2.0;
            b1 = -(1.0 + c);
            b2 = (1.0 + c) / 2.0;
            a0 = 1.0 + alpha;
            a1 = -2.0 * c;
            a2 = 1.0 - alpha;
        }
        FilterType::BP => {
            b0 = alpha;
            b1 = 0.0;
            b2 = -alpha;
            a0 = 1.0 + alpha;
            a1 = -2.0 * c;
            a2 = 1.0 - alpha;
        }
        FilterType::AP => {
            b0 = 1.0 - alpha;
            b1 = -2.0 * c;
            b2 = 1.0 + alpha;
            a0 = 1.0 + alpha;
            a1 = -2.0 * c;
            a2 = 1.0 - alpha;
        }
        FilterType::PK => {
            b0 = 1.0 + alpha * a;
            b1 = -2.0 * c;
            b2 = 1.0 - alpha * a;
            a0 = 1.0 + alpha / a;
            a1 = -2.0 * c;
            a2 = 1.0 - alpha / a;
        }
    }
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/// |H(e^jw)| in dB of a normalised biquad.
pub fn mag_db(co: &Coefs, f: f64, fs: f64) -> f64 {
    let w = 2.0 * PI * f / fs;
    let (s1, c1) = w.sin_cos();
    let (s2, c2) = (2.0 * w).sin_cos();
    let nr = co[0] + co[1] * c1 + co[2] * c2;
    let ni = -(co[1] * s1 + co[2] * s2);
    let dr = 1.0 + co[3] * c1 + co[4] * c2;
    let di = -(co[3] * s1 + co[4] * s2);
    let num = nr * nr + ni * ni;
    let den = dr * dr + di * di;
    10.0 * (num.max(1e-30) / den.max(1e-30)).log10()
}

pub fn log_grid(n: usize, f0: f64, f1: f64) -> Vec<f64> {
    let r = (f1 / f0).ln();
    (0..n).map(|i| f0 * (r * i as f64 / (n - 1) as f64).exp()).collect()
}

pub fn band_coefs(b: &Band, form: ShelfForm) -> Coefs {
    biquad(b.kind, b.freq, b.eff_gain(), b.q, DISPLAY_FS, form)
}

/// Response of one band on `grid`, added into `out`.
pub fn add_band(b: &Band, grid: &[f64], form: ShelfForm, out: &mut [f64]) {
    let co = band_coefs(b, form);
    for (o, f) in out.iter_mut().zip(grid) {
        *o += mag_db(&co, *f, DISPLAY_FS);
    }
}

pub fn band_curve(b: &Band, grid: &[f64], form: ShelfForm) -> Vec<f64> {
    let mut out = vec![0.0; grid.len()];
    add_band(b, grid, form, &mut out);
    out
}

/// Sum of every enabled band (without preamp).
pub fn eq_curve(bands: &[Band], grid: &[f64], form: ShelfForm) -> Vec<f64> {
    let mut out = vec![0.0; grid.len()];
    for b in bands.iter().filter(|b| b.enabled) {
        add_band(b, grid, form, &mut out);
    }
    out
}

/// Auto preamp: the largest boost of the curve, negated, rounded down to 0.1 dB (never louder).
pub fn auto_preamp(bands: &[Band], form: ShelfForm) -> f64 {
    let grid = log_grid(1024, 20.0, 20000.0);
    let max = eq_curve(bands, &grid, form).into_iter().fold(0.0f64, f64::max);
    if max <= 0.0 {
        0.0
    } else {
        -(max * 10.0 - 1e-9).ceil() / 10.0
    }
}

pub fn effective_preamp(p: &Profile, form: ShelfForm) -> f64 {
    match p.preamp_mode {
        PreampMode::Manual => p.preamp,
        PreampMode::Auto => auto_preamp(&p.bands, form),
    }
}

/// A frequency-response curve: (Hz, dB) points sorted by frequency.
pub type Curve = Vec<(f64, f64)>;

/// Linear interpolation on log f.
pub fn sample(points: &[(f64, f64)], f: f64) -> f64 {
    let Some(first) = points.first() else { return f64::NAN };
    if f <= first.0 {
        return first.1;
    }
    let last = points[points.len() - 1];
    if f >= last.0 {
        return last.1;
    }
    let (mut lo, mut hi) = (0, points.len() - 1);
    while hi - lo > 1 {
        let m = (lo + hi) >> 1;
        if points[m].0 <= f {
            lo = m;
        } else {
            hi = m;
        }
    }
    let (fa, va) = points[lo];
    let (fb, vb) = points[hi];
    let t = (f / fa).ln() / (fb / fa).ln();
    va + (vb - va) * t
}

/// Shift a curve so its mean over 300–3000 Hz is 0 dB.
pub fn normalise(points: &[(f64, f64)]) -> Curve {
    let (mut s, mut n, mut f) = (0.0, 0.0, 300.0);
    while f <= 3000.0 {
        s += sample(points, f);
        n += 1.0;
        f *= 1.05;
    }
    let off = s / n;
    points.iter().map(|(f, v)| (*f, v - off)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_preamp_never_above_zero() {
        let bands = [Band::new(FilterType::PK, 1000.0, 6.3, 1.0)];
        assert_eq!(auto_preamp(&bands, ShelfForm::Q), -6.3);
    }
    #[test]
    fn peak_gain_at_centre() {
        let co = biquad(FilterType::PK, 1000.0, 6.0, 1.0, DISPLAY_FS, ShelfForm::Q);
        assert!((mag_db(&co, 1000.0, DISPLAY_FS) - 6.0).abs() < 1e-9);
    }
}
