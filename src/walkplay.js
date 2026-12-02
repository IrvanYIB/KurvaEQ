// WalkPlay HID PEQ protocol (CrinEar Protocol Micro / Max, TRN Black Pearl, TANCHJIM SPACE II, EPZ TP65, Moondrop Echo-A).
// Port of Contour's WalkPlay.kt (Apache-2.0), itself a port of devicePEQ's walkplayHidHandler.js (0BSD).
// Offsets are WebHID style: d[0] is the first byte after the report ID (0x4B). Output payload = 63 bytes.
import { qScale, isPass } from './devices.js';
import { effectivePreamp } from './dsp.js';

export const REPORT_ID = 0x4B;
export const PAYLOAD = 63;
const READ = 0x80, WRITE = 0x01, END = 0x00;
const CMD_GAIN = 0x03, CMD_PEQ = 0x09, CMD_VERSION = 0x0C;

export const jsRound = x => Math.floor(x + 0.5);
const toInt32 = x => Math.trunc(x) | 0;

export function payload(...bytes) {
  const d = new Uint8Array(PAYLOAD);
  bytes.forEach((v, i) => { d[i] = v & 0xFF; });
  return d;
}

export const versionRequest = () => payload(READ, CMD_VERSION, END);
export const slotRequest = () => payload(READ, CMD_PEQ, END);
export const bandRequest = i => payload(READ, CMD_PEQ, 0, 0, i, END);
export const preampRequest = () => payload(READ, CMD_GAIN, END);

const u16 = (d, i) => d[i] | (d[i + 1] << 8);

export const isReply = (d, cmd) => d.length >= 3 && d[0] === READ && d[1] === cmd;
export const isBandReply = (d, i) => isReply(d, CMD_PEQ) && d.length >= 36 && d[4] === i;

export function parseVersion(d) {
  return String.fromCharCode(d[3], d[4], d[5]).replace(/\0+$/, '');
}
export const parseSlot = d => d[35];
export const parsePreamp = d => (d[4] << 24) >> 24;

export function parseBand(d) {
  const freq = u16(d, 27), q256 = u16(d, 29);
  let g = u16(d, 31); if (g > 32767) g -= 65536;
  const type = d[33];
  return { index: d[4], freq, q256, gain256: g, type, slot: d[35], biquad: d.slice(7, 27) };
}

// ---- biquad (computeIIRFilter): 5 x int32 LE Q30, b0 b1 b2 -a1 -a2 normalised by a0 ----------------------
function scaled(freq, gain, q, code, rate) {
  const a = Math.sqrt(Math.pow(10, gain / 20));
  const w0 = freq * 6.283185307179586 / rate;
  const s = Math.sin(w0), c = Math.cos(w0);
  const alpha = s / (2 * q);
  let b0, b1, b2, a0, a1, a2;
  if (code === 1 || code === 3) {
    const sa = (s / 2) * Math.sqrt((a + 1 / a) * (1 / q - 1) + 2);
    const k = 2 * Math.sqrt(a) * sa;
    if (code === 1) {
      b0 = a * ((a + 1) - (a - 1) * c + k); b1 = 2 * a * ((a - 1) - (a + 1) * c);
      b2 = a * ((a + 1) - (a - 1) * c - k); a0 = (a + 1) + (a - 1) * c + k;
      a1 = -2 * ((a - 1) + (a + 1) * c); a2 = (a + 1) + (a - 1) * c - k;
    } else {
      b0 = a * ((a + 1) + (a - 1) * c + k); b1 = -2 * a * ((a - 1) + (a + 1) * c);
      b2 = a * ((a + 1) + (a - 1) * c - k); a0 = (a + 1) - (a - 1) * c + k;
      a1 = 2 * ((a - 1) - (a + 1) * c); a2 = (a + 1) - (a - 1) * c - k;
    }
  } else if (code === 4 || code === 5) {
    if (code === 4) { b0 = (1 - c) / 2; b1 = 1 - c; b2 = (1 - c) / 2; }
    else { b0 = (1 + c) / 2; b1 = -(1 + c); b2 = (1 + c) / 2; }
    a0 = 1 + alpha; a1 = -2 * c; a2 = 1 - alpha;
  } else {
    b0 = 1 + alpha * a; b1 = -2 * c; b2 = 1 - alpha * a;
    a0 = 1 + alpha / a; a1 = -2 * c; a2 = 1 - alpha / a;
  }
  const S = 1073741824;
  return [b0 / a0 * S, b1 / a0 * S, b2 / a0 * S, -a1 / a0 * S, -a2 / a0 * S];
}

export function computeIir(freq, gain, q, code, rate = 96000, wrap = false) {
  const v = scaled(freq, gain, q, code, rate);
  if (!v.every(Number.isFinite)) throw new Error(`The ${freq} Hz filter has no valid biquad at Q ${q} (shelf Q too high for this gain).`);
  const out = new Uint8Array(20);
  v.forEach((x, i) => {
    const k = i < 3 ? jsRound(x) : -jsRound(-x);
    if (!wrap && (k > 2147483647 || k < -2147483648)) throw new Error(`The ${freq} Hz filter overflows the DAC's coefficient range; lower the gain or change Q.`);
    const n = toInt32(k);
    out[i * 4] = n & 0xFF; out[i * 4 + 1] = (n >> 8) & 0xFF; out[i * 4 + 2] = (n >> 16) & 0xFF; out[i * 4 + 3] = (n >> 24) & 0xFF;
  });
  return out;
}

/** A band as the registers will hold it. */
export function registers(w) {
  let g = toInt32(jsRound(w.gain * 256)) & 0xFFFF; if (g > 32767) g -= 65536;
  return { index: w.index, freq: toInt32(w.freq) & 0xFFFF, q256: toInt32(jsRound(w.q * w.qScale * 256)) & 0xFFFF, gain256: g, type: w.code };
}

export function bandWriteReport(w, slot, lenByte = 0x18) {
  const bq = computeIir(w.freq, w.gain, w.q, w.code, w.rate, w.wrap);
  const r = registers(w);
  const g = r.gain256 & 0xFFFF;
  const d = new Uint8Array(PAYLOAD);
  d.set([WRITE, CMD_PEQ, lenByte, 0, w.index, 0, 0], 0);
  d.set(bq, 7);
  d.set([r.freq & 0xFF, r.freq >> 8, r.q256 & 0xFF, r.q256 >> 8, g & 0xFF, g >> 8, w.code, 0, slot, END], 27);
  return d;
}

export const preampWriteReport = db => payload(WRITE, CMD_GAIN, 0x02, 0x00, toInt32(jsRound(db)) & 0xFF);
const TEMP_WRITE = () => payload(WRITE, 0x0A, 0x04, 0x00, 0x00, 0xFF, 0xFF, END);

/** Steps [{data, wait}] of a full send, per the device's proven sequence. */
export function writeSteps(dev, plan, slot, current) {
  const bandLen = dev.bandLen || 0x18;
  const steps = [];
  if (dev.writeSequence === 'tp65') {
    const changed = plan.bands.filter(b => {
      const c = current && current[b.index];
      const r = registers(b);
      return !c || c.freq !== r.freq || c.q256 !== r.q256 || c.gain256 !== r.gain256 || c.type !== r.type;
    });
    changed.forEach((b, i) => steps.push({ data: bandWriteReport(b, slot), wait: i === changed.length - 1 ? 120 : 20, what: `band ${b.index + 1}` }));
    steps.push({ data: TEMP_WRITE(), wait: 250, what: 'apply' });
    return steps;
  }
  if (dev.writeSequence === 'trn') {
    plan.bands.forEach(b => steps.push({ data: bandWriteReport(b, slot, bandLen), wait: 25, what: `band ${b.index + 1}` }));
    steps.push({ data: TEMP_WRITE(), wait: 50, what: 'commit' });
    steps.push({ data: preampWriteReport(plan.preamp), wait: 50, what: 'preamp' });
    steps.push({ data: payload(WRITE, 0x01, END), wait: 200, what: 'flash EQ' });
    steps.push({ data: payload(WRITE, 0x04, END), wait: 200, what: 'flash preamp' });
    return steps;
  }
  plan.bands.forEach((b, i) => steps.push({ data: bandWriteReport(b, slot, bandLen), wait: i === plan.bands.length - 1 ? 120 : 20, what: `band ${b.index + 1}` }));
  steps.push({ data: preampWriteReport(plan.preamp), wait: 50, what: 'preamp' });
  steps.push({ data: payload(WRITE, 0x05, END), wait: 20, what: 'commit 1' });
  steps.push({ data: payload(WRITE, 0x17, END), wait: 20, what: 'commit 2' });
  steps.push({ data: TEMP_WRITE(), wait: 50, what: 'temp write' });
  steps.push({ data: payload(WRITE, 0x01, 0x01, END), wait: 200, what: 'flash' });
  return steps;
}

/** Profile -> what goes to the DAC: every slot of the bank, the preamp register (whole dB, rounded down). */
export function plan(dev, profile) {
  const active = profile.bands.filter(b => b.enabled !== false);
  if (active.length > dev.bands) throw new Error(`${dev.name} takes at most ${dev.bands} bands.`);
  let hsOffset = 0;
  const warnings = [];
  const bands = [];
  for (let i = 0; i < dev.bands; i++) {
    const b = active[i];
    if (!b) { const f = dev.flat[i]; bands.push({ index: i, freq: f.freq, gain: 0, q: f.q, code: 2, qScale: 1, rate: dev.coefRate, wrap: dev.wrapQ30 }); continue; }
    if (!(b.type in dev.types)) throw new Error(`Band ${i + 1}: filter type ${b.type} is not supported by ${dev.name}.`);
    let type = b.type, gain = isPass(b.type) ? 0 : b.gain;
    if (dev.emulation === 'micro-hs-as-ls' && type === 'HS') { type = 'LS'; hsOffset += gain; gain = -gain; }
    bands.push({ index: i, freq: Math.round(b.freq), gain, q: b.q, code: dev.types[type], qScale: qScale(dev, type), rate: dev.coefRate, wrap: dev.wrapQ30 });
  }
  let pre = effectivePreamp(profile, dev.shelfForm) + hsOffset;
  pre = Math.floor(pre + 1e-6);
  if (!dev.preamp.writable) pre = 0;
  if (pre > dev.preamp.max) { warnings.push(`Preamp limited to ${dev.preamp.max} dB (the curve plays slightly quieter).`); pre = dev.preamp.max; }
  if (pre < dev.preamp.min) { warnings.push(`Preamp limited to ${dev.preamp.min} dB.`); pre = dev.preamp.min; }
  bands.forEach(b => computeIir(b.freq, b.gain, b.q, b.code, b.rate, b.wrap)); // validate before anything is sent
  return { bands, preamp: pre, warnings };
}

/** Registers read from the DAC -> an editable profile (intended domain). */
export function toProfile(dev, state) {
  const codeToType = {};
  for (const [t, c] of Object.entries(dev.types)) if (!(c in codeToType) || t !== 'HS') codeToType[c] = t;
  if (dev.types.HS === 3) codeToType[3] = 'HS';
  const flat = dev.flat;
  const bands = [];
  let hsOffset = 0;
  state.bands.forEach((r, i) => {
    if (r.freq === 0 || r.freq === 0xFFFF || r.q256 === 0) return;
    const type = codeToType[r.type] || 'PK';
    const gain = Math.round(r.gain256 / 256 * 100) / 100;
    const isFlat = type === 'PK' && gain === 0 && flat[i] && r.freq === flat[i].freq && Math.abs(r.q256 - jsRound(flat[i].q * 256)) <= 1;
    if (isFlat) return;
    bands.push({ type, freq: r.freq, gain: isPass(type) ? 0 : gain, q: Math.round(r.q256 / 256 / qScale(dev, type) * 1000) / 1000, enabled: true });
  });
  return { bands, preamp: state.preamp, preampMode: 'manual', hsOffset };
}

// ---- session -----------------------------------------------------------------------------------------------
export class WalkPlaySession {
  constructor(dev, link) { this.dev = dev; this.link = link; }

  async ask(data, match, timeout = 600) {
    return this.link.request(REPORT_ID, data, (id, d) => id === REPORT_ID && match(d), timeout);
  }

  async read() {
    const n = this.dev.bands;
    const version = parseVersion(await this.ask(versionRequest(), d => isReply(d, CMD_VERSION), 2000));
    const slot = parseSlot(await this.ask(slotRequest(), d => isReply(d, CMD_PEQ)));
    const bands = [];
    for (let i = 0; i < n; i++) {
      let d;
      try { d = await this.ask(bandRequest(i), x => isBandReply(x, i)); }
      catch (e) { await this.link.sleep(60); d = await this.ask(bandRequest(i), x => isBandReply(x, i)); }
      bands.push(parseBand(d));
    }
    const preamp = parsePreamp(await this.ask(preampRequest(), d => isReply(d, CMD_GAIN)));
    return { family: 'walkplay', version, slot, bands, preamp };
  }

  async write(profile, onProgress = () => {}) {
    const dev = this.dev;
    const p = plan(dev, profile);
    const before = await this.read();
    const steps = writeSteps(dev, p, before.slot, before.bands);
    for (let i = 0; i < steps.length; i++) {
      await this.link.send(REPORT_ID, steps[i].data);
      onProgress(i + 1, steps.length + 1, steps[i].what);
      await this.link.sleep(steps[i].wait);
    }
    const after = await this.read();
    onProgress(steps.length + 1, steps.length + 1, 'verifikasi');
    const problems = [];
    p.bands.forEach(b => {
      const e = registers(b), a = after.bands[b.index];
      if (!a || a.freq !== e.freq || a.q256 !== e.q256 || a.gain256 !== e.gain256 || a.type !== e.type) problems.push(`band ${b.index + 1}`);
    });
    if (dev.preamp.writable && after.preamp !== p.preamp) problems.push('preamp');
    if (after.slot !== before.slot) problems.push('slot');
    return { ok: problems.length === 0, problems, warnings: p.warnings, state: after, plan: p };
  }
}
