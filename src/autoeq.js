// AutoEQ: fit the DAC's bands so measurement + EQ follows a target curve (graph-based tuning).
import { bandCurve, logGrid, sampleCurve, normalise } from './dsp.js';
import { qRange } from './devices.js';

export function autoEq(dev, measurement, target, opt = {}) {
  const maxBoost = opt.maxBoost ?? Math.min(6, dev.gain[1]);
  const fitTo = opt.fitTo ?? 10000;
  const nBands = Math.min(opt.bands ?? dev.bands, dev.bands);
  const useShelves = opt.shelves !== false;
  const grid = logGrid(192, 20, 20000);
  const m = normalise(measurement), t = normalise(target);
  const err = Array.from(grid, f => sampleCurve(t, f) - sampleCurve(m, f));
  const w = Array.from(grid, f => (f <= fitTo ? 1 : 0.15) * (f < 25 ? 0.5 : 1));
  const shelfForm = dev.shelfForm;
  const qr = type => qRange(dev, type);
  const clampBand = b => {
    const [qa, qb] = qr(b.type);
    b.freq = Math.min(Math.max(b.freq, Math.max(20, dev.freq[0])), Math.min(dev.freq[1], 16000));
    b.gain = Math.min(Math.max(b.gain, dev.gain[0]), Math.min(dev.gain[1], maxBoost));
    b.q = Math.min(Math.max(b.q, Math.max(qa, b.type === 'PK' ? 0.3 : qa)), Math.min(qb, b.type === 'PK' ? 6 : qb));
    return b;
  };
  const bands = [];
  const curves = [];
  const add = b => { clampBand(b); bands.push(b); curves.push(bandCurve(b, grid, shelfForm)); };
  const mean = (a, b) => { let s = 0, n = 0; grid.forEach((f, i) => { if (f >= a && f <= b) { s += err[i]; n++; } }); return n ? s / n : 0; };

  if (useShelves && 'LS' in dev.types && nBands >= 3) add({ type: 'LS', freq: 105, gain: mean(20, 90), q: Math.min(0.7, qr('LS')[1]), enabled: true });
  if (useShelves && 'HS' in dev.types && nBands >= 4) add({ type: 'HS', freq: 10000, gain: mean(9000, 15000) * 0.5, q: Math.min(0.7, qr('HS')[1]), enabled: true });

  const residual = () => err.map((e, i) => e - curves.reduce((s, c) => s + c[i], 0));
  while (bands.length < nBands) {
    const r = residual();
    const sm = r.map((_, i) => { let s = 0, n = 0; for (let k = Math.max(0, i - 3); k <= Math.min(r.length - 1, i + 3); k++) { s += r[k]; n++; } return s / n; });
    let best = -1, bv = 0;
    grid.forEach((f, i) => { if (f < 30 || f > fitTo) return; const v = Math.abs(sm[i]) * w[i]; if (v > bv) { bv = v; best = i; } });
    if (best < 0 || bv < 0.25) break;
    add({ type: 'PK', freq: grid[best], gain: sm[best], q: 1.4, enabled: true });
  }

  const cost = () => {
    let s = 0;
    for (let i = 0; i < grid.length; i++) {
      let e = err[i];
      for (const c of curves) e -= c[i];
      s += w[i] * e * e;
    }
    return s;
  };
  let base = cost();
  const steps = [0.12, 0.6, 0.18]; // log2 freq, dB, log2 q
  for (let round = 0; round < 50; round++) {
    let improved = false;
    const scale = round < 20 ? 1 : round < 35 ? 0.5 : 0.25;
    for (let j = 0; j < bands.length; j++) {
      for (let p = 0; p < 3; p++) {
        if (p === 2 && bands[j].type !== 'PK' && round < 10) continue;
        for (const dir of [1, -1]) {
          const b = bands[j], old = { ...b };
          if (p === 0) b.freq *= Math.pow(2, dir * steps[0] * scale);
          if (p === 1) b.gain += dir * steps[1] * scale;
          if (p === 2) b.q *= Math.pow(2, dir * steps[2] * scale);
          clampBand(b);
          const oldCurve = curves[j];
          curves[j] = bandCurve(b, grid, shelfForm);
          const c = cost();
          if (c < base - 1e-6) { base = c; improved = true; break; }
          Object.assign(b, old); curves[j] = oldCurve;
        }
      }
    }
    if (!improved && scale === 0.25) break;
  }
  const out = bands.map(b => ({
    type: b.type, freq: Math.round(b.freq), gain: Math.round(b.gain * 10) / 10, q: Math.round(b.q * 100) / 100, enabled: true,
  })).filter(b => Math.abs(b.gain) >= 0.2).sort((a, b) => a.freq - b.freq);
  const rms = Math.sqrt(base / w.reduce((s, x) => s + x, 0));
  return { bands: out, rms };
}

/** Simple built-in targets (parametric, no third-party data): flat, and a tilt + bass shelf. */
export function makeTarget(kind, bassDb = 0, tiltDbPerOct = 0) {
  const pts = [];
  for (let f = 20; f <= 20000; f *= 1.03) {
    let v = tiltDbPerOct * Math.log2(f / 1000);
    if (bassDb) v += bassDb / (1 + Math.pow(f / 105, 2)); // gentle 2nd-order style shelf at 105 Hz
    pts.push([f, v]);
  }
  return pts;
}
