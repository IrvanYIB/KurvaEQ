// Display DSP: RBJ cookbook biquads evaluated on a log frequency grid.
// shelfForm 'q'    : shelf alpha = sin(w0)/(2Q)  (DAC builds the shelf from its registers)
// shelfForm 'slope': shelf slope S = Q            (DAC plays the coefficients, e.g. Protocol Micro)

export const DISPLAY_FS = 96000;

export function biquad(type, freq, gain, q, fs = DISPLAY_FS, shelfForm = 'q') {
  const A = Math.pow(10, gain / 40);
  const w0 = 2 * Math.PI * freq / fs;
  const s = Math.sin(w0), c = Math.cos(w0);
  const alpha = s / (2 * q);
  let b0, b1, b2, a0, a1, a2;
  switch (type) {
    case 'LS': case 'HS': {
      let k;
      if (shelfForm === 'slope') {
        const r = (A + 1 / A) * (1 / q - 1) + 2;
        k = 2 * Math.sqrt(A) * (s / 2) * Math.sqrt(Math.max(r, 0));
      } else k = 2 * Math.sqrt(A) * alpha;
      if (type === 'LS') {
        b0 = A * ((A + 1) - (A - 1) * c + k); b1 = 2 * A * ((A - 1) - (A + 1) * c); b2 = A * ((A + 1) - (A - 1) * c - k);
        a0 = (A + 1) + (A - 1) * c + k; a1 = -2 * ((A - 1) + (A + 1) * c); a2 = (A + 1) + (A - 1) * c - k;
      } else {
        b0 = A * ((A + 1) + (A - 1) * c + k); b1 = -2 * A * ((A - 1) + (A + 1) * c); b2 = A * ((A + 1) + (A - 1) * c - k);
        a0 = (A + 1) - (A - 1) * c + k; a1 = 2 * ((A - 1) - (A + 1) * c); a2 = (A + 1) - (A - 1) * c - k;
      }
      break;
    }
    case 'LP': b0 = (1 - c) / 2; b1 = 1 - c; b2 = (1 - c) / 2; a0 = 1 + alpha; a1 = -2 * c; a2 = 1 - alpha; break;
    case 'HP': b0 = (1 + c) / 2; b1 = -(1 + c); b2 = (1 + c) / 2; a0 = 1 + alpha; a1 = -2 * c; a2 = 1 - alpha; break;
    case 'BP': b0 = alpha; b1 = 0; b2 = -alpha; a0 = 1 + alpha; a1 = -2 * c; a2 = 1 - alpha; break;
    case 'AP': b0 = 1 - alpha; b1 = -2 * c; b2 = 1 + alpha; a0 = 1 + alpha; a1 = -2 * c; a2 = 1 - alpha; break;
    default: // PK
      b0 = 1 + alpha * A; b1 = -2 * c; b2 = 1 - alpha * A; a0 = 1 + alpha / A; a1 = -2 * c; a2 = 1 - alpha / A;
  }
  return [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
}

/** |H(e^jw)| in dB of a normalised biquad [b0,b1,b2,a1,a2]. */
export function magDb(co, f, fs = DISPLAY_FS) {
  const w = 2 * Math.PI * f / fs;
  const c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2 * w), s2 = Math.sin(2 * w);
  const nr = co[0] + co[1] * c1 + co[2] * c2, ni = -(co[1] * s1 + co[2] * s2);
  const dr = 1 + co[3] * c1 + co[4] * c2, di = -(co[3] * s1 + co[4] * s2);
  const num = nr * nr + ni * ni, den = dr * dr + di * di;
  return 10 * Math.log10(Math.max(num, 1e-30) / Math.max(den, 1e-30));
}

export function logGrid(n = 384, f0 = 20, f1 = 20000) {
  const out = new Float64Array(n);
  const r = Math.log(f1 / f0);
  for (let i = 0; i < n; i++) out[i] = f0 * Math.exp(r * i / (n - 1));
  return out;
}

export function bandCurve(band, grid, shelfForm = 'q') {
  const g = band.type === 'LP' || band.type === 'HP' || band.type === 'BP' || band.type === 'AP' ? 0 : band.gain;
  const co = biquad(band.type, band.freq, g, band.q, DISPLAY_FS, shelfForm);
  return Array.from(grid, f => magDb(co, f));
}

/** Sum of every enabled band (without preamp). */
export function eqCurve(bands, grid, shelfForm = 'q') {
  const out = new Float64Array(grid.length);
  for (const b of bands) {
    if (b.enabled === false) continue;
    const c = bandCurve(b, grid, shelfForm);
    for (let i = 0; i < out.length; i++) out[i] += c[i];
  }
  return out;
}

/** Auto preamp: the largest boost of the curve, negated, rounded down to 0.1 dB (never louder). */
export function autoPreamp(bands, shelfForm = 'q') {
  const grid = logGrid(1024);
  const c = eqCurve(bands, grid, shelfForm);
  let max = 0;
  for (const v of c) if (v > max) max = v;
  return max <= 0 ? 0 : -Math.ceil(max * 10 - 1e-9) / 10;
}

export function effectivePreamp(profile, shelfForm = 'q') {
  return profile.preampMode === 'manual' ? profile.preamp : autoPreamp(profile.bands, shelfForm);
}

/** Linear interpolation of a frequency-response curve (points sorted by f) on log f. */
export function sampleCurve(points, f) {
  if (!points || !points.length) return NaN;
  if (f <= points[0][0]) return points[0][1];
  const last = points[points.length - 1];
  if (f >= last[0]) return last[1];
  let lo = 0, hi = points.length - 1;
  while (hi - lo > 1) { const m = (lo + hi) >> 1; if (points[m][0] <= f) lo = m; else hi = m; }
  const [fa, va] = points[lo], [fb, vb] = points[hi];
  const t = Math.log(f / fa) / Math.log(fb / fa);
  return va + (vb - va) * t;
}

/** Normalise a curve so its mean over 300–3000 Hz is 0 dB. */
export function normalise(points) {
  let s = 0, n = 0;
  for (let f = 300; f <= 3000; f *= 1.05) { s += sampleCurve(points, f); n++; }
  const off = s / n;
  return points.map(([f, v]) => [f, v - off]);
}
