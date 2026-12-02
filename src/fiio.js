// FiiO / JadeAudio / SnowSky HID PEQ protocol (KA15, K13 R2R, Melody, Tiny A, JIEZI, RETRO NANO, JA11).
// Port of Contour's FiioCodec.kt / NativeSession.kt (Apache-2.0), from devicePEQ's fiioUsbHidHandler.js (0BSD).
// Frame: HDR1 HDR2 00 SEQ CMD LEN DATA... CRC EE   (bb 0b = get, aa 0a = set)
import { qScale, isPass } from './devices.js';
import { effectivePreamp } from './dsp.js';

export const BAND = 0x15, SLOT = 0x16, PREAMP = 0x17, COUNT = 0x18, SAVE = 0x19, NAME = 0x30;

export function crc8Maxim(bytes) {
  let crc = 0;
  for (const b of bytes) {
    crc ^= b;
    for (let i = 0; i < 8; i++) crc = (crc & 1) ? (crc >>> 1) ^ 0x8C : crc >>> 1;
  }
  return crc;
}

export class FiioCodec {
  constructor(dev) { this.dev = dev; this.seq = 0; }

  frame(cmd, data, set) {
    const hdr = set ? [0xAA, 0x0A] : [0xBB, 0x0B];
    if (!this.dev.checksum) return Uint8Array.from([...hdr, 0, 0, cmd, data.length, ...data, 0, 0xEE]);
    const body = [...hdr, 0, this.seq++ & 0xFF, cmd, data.length, ...data];
    return Uint8Array.from([...body, crc8Maxim(body), 0xEE]);
  }
  query(cmd, data = []) { return this.frame(cmd, data, false); }
  set(cmd, data) { return this.frame(cmd, data, true); }

  /** Logical reply length by command (stale bytes after EE are ignored). */
  static dataLen(cmd) { return { [SLOT]: 1, [COUNT]: 1, [PREAMP]: 2, [BAND]: 8, [NAME]: 10, [SAVE]: 1 }[cmd]; }

  static isGetReply(d, cmd, idx) {
    if (d.length < 8 || d[0] !== 0xBB || d[1] !== 0x0B || d[4] !== cmd) return false;
    if ((cmd === BAND || cmd === NAME) && idx !== undefined && d[6] !== idx) return false;
    const n = FiioCodec.dataLen(cmd);
    return d.length >= n + 8;
  }
}

const word = (d, i) => (d[i] << 8) | d[i + 1];
const sword = (d, i) => (word(d, i) << 16) >> 16;
const pair = v => [(v >>> 8) & 0xFF, v & 0xFF];
const tenthsDown = v => Math.floor(v * 10 + 1e-6);

export function parseBand(d) {
  return { index: d[6], gain10: sword(d, 7), freq: word(d, 9), q100: word(d, 11), type: d[13] };
}

/** Profile -> registers (intended -> native: Q x the DAC's measured Q scale, preamp + offset). */
export function plan(dev, profile, targetSlot) {
  const active = profile.bands.filter(b => b.enabled !== false);
  if (active.length > dev.bands) throw new Error(`${dev.name} takes at most ${dev.bands} bands.`);
  const list = [...active];
  if (dev.fixedBandCount) while (list.length < dev.bands) list.push({ type: 'PK', freq: 100, gain: 0, q: 1 });
  const bands = list.map((b, i) => {
    const code = dev.types[b.type];
    if (code === undefined) throw new Error(`Band ${i + 1}: filter type ${b.type} is not supported by ${dev.name}.`);
    const gain10 = isPass(b.type) ? 0 : tenthsDown(b.gain);
    const qn = b.q * qScale(dev, b.type);
    if (qn < dev.qReg[0] - 1e-9 || qn > dev.qReg[1] + 1e-9) throw new Error(`Band ${i + 1}: Q ${b.q} is outside the DAC's range.`);
    return { index: i, gain10, freq: Math.round(b.freq), q100: Math.floor(qn * 100 + 0.5), type: code };
  });
  const warnings = [];
  let pre = effectivePreamp(profile, dev.shelfForm);
  pre = dev.preamp.whole ? Math.floor(pre + 1e-6) : Math.floor(pre * 10 + 1e-6) / 10;
  if (pre > dev.preamp.max) { warnings.push(`Preamp limited to ${dev.preamp.max} dB.`); pre = dev.preamp.max; }
  if (pre < dev.preamp.min) { warnings.push(`Preamp limited to ${dev.preamp.min} dB.`); pre = dev.preamp.min; }
  const preamp10 = Math.round(pre * 10) + Math.round(dev.preamp.offset * 10);
  return { slot: targetSlot, count: bands.length, preamp10, bands, preampDb: pre, warnings };
}

const qSlack = q => 1 + Math.floor(q / 250);

export function matches(expected, actual) {
  if (expected.slot !== actual.slot || expected.count !== actual.count || expected.preamp10 !== actual.preamp10) return false;
  return expected.bands.every((e, i) => {
    const a = actual.bands[i];
    return a && a.freq === e.freq && a.gain10 === e.gain10 && a.type === e.type && Math.abs(a.q100 - e.q100) <= qSlack(e.q100);
  });
}

export function toProfile(dev, state) {
  const byCode = Object.fromEntries(Object.entries(dev.types).map(([t, c]) => [c, t]));
  const bands = [];
  for (const r of state.bands) {
    if (r.freq === 0) continue;
    const type = byCode[r.type] || 'PK';
    if (type === 'PK' && r.gain10 === 0 && r.freq === 100 && Math.abs(r.q100 - Math.round(qScale(dev, 'PK') * 100)) <= 1) continue; // neutral padding
    bands.push({ type, freq: r.freq, gain: isPass(type) ? 0 : r.gain10 / 10, q: Math.round(r.q100 / 100 / qScale(dev, type) * 1000) / 1000, enabled: true });
  }
  return { bands, preamp: (state.preamp10 - Math.round(dev.preamp.offset * 10)) / 10, preampMode: 'manual' };
}

export class FiioSession {
  constructor(dev, link) { this.dev = dev; this.link = link; this.c = new FiioCodec(dev); }

  get rid() { return this.dev.reportId; }

  async q(cmd, data = [], timeout = 700) {
    const idx = data.length ? data[0] : undefined;
    const f = this.c.query(cmd, data);
    if (this.dev.snowsky) await this.link.drain(this.rid, 5);
    return this.link.request(this.rid, f, (id, d) => id === this.rid && FiioCodec.isGetReply(d, cmd, idx), timeout);
  }
  async retry(fn, n = 6, gap = 400) {
    let last;
    for (let i = 0; i < n; i++) {
      try { return await fn(); } catch (e) { last = e; if (!/timeout/i.test(e.message)) throw e; await this.link.sleep(gap); }
    }
    throw last;
  }
  async setFrame(cmd, data, requireEcho = false) {
    const f = this.c.set(cmd, data);
    if (!this.dev.consumeEchoes) { await this.link.send(this.rid, f); if (this.dev.writeGapMs) await this.link.sleep(this.dev.writeGapMs); return; }
    try {
      await this.link.request(this.rid, f, (id, d) => id === this.rid && d[0] === 0xAA && d[1] === 0x0A && d[4] === cmd, 600);
    } catch (e) { if (requireEcho || !/timeout/i.test(e.message)) throw e; }
  }

  async readNames() {
    const s = this.dev.slots;
    if (s.names === 'none') return {};
    const out = {};
    const sorted = [...s.user].sort((a, b) => a - b);
    for (const slot of sorted) {
      const idx = s.names === 'slot' ? slot : sorted.indexOf(slot);
      try {
        const d = await this.q(NAME, [idx]);
        let name = '';
        for (let i = 7; i < 7 + s.nameLength; i++) { if (!d[i]) break; if (d[i] >= 0x20 && d[i] < 0x7F) name += String.fromCharCode(d[i]); }
        out[slot] = name;
      } catch { /* names are cosmetic */ }
    }
    return out;
  }

  /**
   * Read the active bank. With [expectedSlot], the DAC's own answer for the active slot is checked
   * before and after the bands are read, so data is never labelled with a slot it did not come from.
   */
  async readBody(expectedSlot) {
    const slot = (await this.q(SLOT))[6];
    if (expectedSlot !== undefined && slot !== expectedSlot) throw new Error(`The DAC is on slot ${slot}, not ${expectedSlot}; was a button pressed on the DAC? Try again.`);
    const st = await this.readBank(slot);
    if (expectedSlot !== undefined) {
      const closing = (await this.q(SLOT))[6];
      if (closing !== slot) throw new Error(`The DAC switched from slot ${slot} to ${closing} while it was being read; was a button pressed on the DAC? Try again.`);
    }
    return st;
  }

  async readBank(slot) {
    const count = (await this.q(COUNT))[6];
    let preamp10 = 0, bands = [];
    let pd;
    if (this.dev.bypassPreampAnswersAsCount && slot === this.dev.slots.bypass) {
      pd = await this.link.request(this.rid, this.c.query(PREAMP), (id, d) => id === this.rid && d[0] === 0xBB && (d[4] === PREAMP || (d[4] === COUNT && d[6] === 0)), 700);
      if (pd[4] === COUNT) return { family: 'fiio', slot, count, preamp10: 0, bands: [], bypass: true };
    } else pd = await this.q(PREAMP);
    preamp10 = sword(pd, 6);
    for (let i = 0; i < count; i++) bands.push(parseBand(await this.q(BAND, [i])));
    return { family: 'fiio', slot, count, preamp10, bands };
  }

  async read() {
    const early = this.dev.slots.names === 'index';
    const names = early ? await this.readNames() : {};
    const st = await this.retry(() => this.readBody());
    if (!this.dev.snowsky && !st.bypass) {
      const closing = (await this.q(SLOT))[6];
      if (closing !== st.slot) throw new Error('The active slot changed while reading; try again.');
    }
    st.names = early ? names : await this.readNames();
    return st;
  }

  async select(slot) {
    if (!this.dev.slots.user.includes(slot)) throw new Error('Not a writable USER slot.');
    await this.setFrame(SLOT, [slot], this.dev.snowsky);
    await this.link.sleep(300);
    const got = (await this.retry(() => this.q(SLOT)))[6];
    if (got !== slot) throw new Error(`The DAC reports slot ${got}, not ${slot}.`);
    return got;
  }

  /**
   * Read several USER slots. The DAC only reports its active slot, so each slot is selected in turn
   * (sound changes briefly), then the slot that was active before is selected again and checked.
   * Returns [{slot, name, state}] in the order asked.
   */
  async readSlots(slots, onProgress = () => {}) {
    const before = await this.read();
    const out = [];
    try {
      for (let i = 0; i < slots.length; i++) {
        onProgress(i, slots.length, slots[i]);
        await this.select(slots[i]);
        const state = await this.retry(() => this.readBody(slots[i]));
        out.push({ slot: slots[i], name: before.names?.[slots[i]] || '', state });
      }
    } finally {
      await this.setFrame(SLOT, [before.slot], this.dev.snowsky);
      await this.link.sleep(300);
      const got = (await this.retry(() => this.q(SLOT)))[6];
      if (got !== before.slot) throw new Error(`Could not switch the DAC back to its original slot (it reports ${got}, expected ${before.slot}).`);
    }
    onProgress(slots.length, slots.length);
    return out;
  }

  async rename(slot, name) {
    const s = this.dev.slots;
    if (s.names === 'none') throw new Error('This DAC does not store slot names.');
    const clean = name.normalize('NFD').toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, s.nameLength);
    if (!clean) throw new Error('Names can only use A–Z and 0–9.');
    const sorted = [...s.user].sort((a, b) => a - b);
    const idx = s.names === 'slot' ? slot : sorted.indexOf(slot);
    const data = s.names === 'slot' ? [idx, ...[...clean].map(c => c.charCodeAt(0)), ...Array(s.nameLength - clean.length).fill(0)]
      : [idx, ...[...clean].map(c => c.charCodeAt(0)), ...Array(s.nameLength - clean.length).fill(0)];
    await this.setFrame(NAME, data);
    return clean;
  }

  async write(profile, targetSlot, onProgress = () => {}) {
    const dev = this.dev;
    const slot = targetSlot ?? dev.slots.user[0];
    const p = plan(dev, profile, slot);
    const total = 5 + p.bands.length;
    let step = 0;
    const tick = what => onProgress(++step, total, what);
    const before = await this.read(); tick('baca');
    if (dev.snowsky || before.slot !== slot) { await this.select(slot); tick('pilih slot'); } else tick('slot aktif');
    await this.setFrame(PREAMP, pair(p.preamp10 & 0xFFFF));
    await this.setFrame(COUNT, [p.count]);
    await this.link.sleep(100);
    tick('preamp');
    for (const b of p.bands) {
      await this.setFrame(BAND, [b.index, ...pair(b.gain10 & 0xFFFF), ...pair(b.freq), ...pair(b.q100), b.type]);
      tick(`band ${b.index + 1}`);
    }
    await this.link.sleep(100);
    const saveFrame = this.c.set(SAVE, [slot]);
    if (dev.disconnectOnSave) {
      try { await this.link.send(this.rid, saveFrame); } catch { /* the DAC leaves the bus */ }
      return { ok: true, pending: true, warnings: [...p.warnings, 'The DAC disconnects after saving. Plug it back in and read it to verify.'], plan: p };
    }
    if (dev.consumeEchoes) {
      try { await this.link.request(this.rid, saveFrame, (id, d) => id === this.rid && d[0] === 0x00 && d[1] === 0xEE, 2500); } catch { /* silence is accepted */ }
    } else await this.link.send(this.rid, saveFrame);
    tick('simpan');
    await this.link.sleep(dev.afterSaveMs);
    let after;
    if (dev.snowsky) {
      const s = (await this.retry(() => this.q(SLOT)))[6];
      if (s !== slot) throw new Error(`After saving, the DAC is on slot ${s}, not ${slot}.`);
      after = await this.retry(() => this.readBody(s));
      after.names = before.names;
    } else after = await this.retry(() => this.read());
    tick('verifikasi');
    const ok = matches(p, after);
    return { ok, problems: ok ? [] : ['values read back differ from what was sent'], warnings: p.warnings, state: after, plan: p };
  }
}
