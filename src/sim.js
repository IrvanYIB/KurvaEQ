// In-memory DAC simulator ("Mode demo"): answers the same frames a real WalkPlay or FiiO DAC answers,
// so the whole read / send / verify path can be tried without hardware. Never used when a real DAC is connected.
import { crc8Maxim } from './fiio.js';
import { jsRound } from './walkplay.js';

export class SimTransport {
  constructor(dev) {
    this.dev = dev; this.onInput = () => {};
    this.info = { vid: dev.vid, pid: dev.pid, productName: dev.name + ' (demo)', outSize: () => 0, kind: 'Demo' };
    if (dev.family === 'walkplay') {
      this.wp = { slot: 0, preamp: 0, bands: dev.flat.slice(0, dev.bands).map((f, i) => ({ freq: f.freq, q256: jsRound(f.q * 256), gain256: 0, type: 2, bq: new Uint8Array(20) })) };
    } else {
      const s = dev.slots;
      this.fi = { active: s.user[0], banks: {}, names: {} };
      for (const slot of [...s.user, ...(s.stock || []), s.bypass].filter(x => x !== undefined)) {
        this.fi.banks[slot] = { preamp10: 0, count: dev.bands, bands: Array.from({ length: dev.bands }, () => ({ gain10: 0, freq: 100, q100: 100, type: 0 })) };
      }
      s.user.forEach((u, i) => { this.fi.names[u] = 'USER' + (i + 1); });
    }
  }
  reply(id, bytes) {
    const d = new Uint8Array(this.dev.family === 'walkplay' ? 63 : 63);
    d.set(bytes);
    setTimeout(() => this.onInput(id, d), 4 + Math.random() * 6);
  }
  async send(id, d) {
    if (this.dev.family === 'walkplay') return this.wpFrame(d);
    return this.fiioFrame(id, d);
  }
  async close() {}

  wpFrame(d) {
    const s = this.wp;
    if (d[0] === 0x80) {
      if (d[1] === 0x0C) return this.reply(0x4B, [0x80, 0x0C, 0, 0x30 + 1, 0x2E, 0x34]);
      if (d[1] === 0x03) return this.reply(0x4B, [0x80, 0x03, 0x02, 0x00, s.preamp & 0xFF]);
      if (d[1] === 0x09) {
        const i = d[2] === 0 && d[4] !== undefined && (d[3] === 0) ? d[4] : 0;
        const b = s.bands[i]; if (!b) return;
        const g = b.gain256 & 0xFFFF;
        const out = new Uint8Array(37);
        out.set([0x80, 0x09, 0, 0, i, 0, 0]); out.set(b.bq, 7);
        out.set([b.freq & 0xFF, b.freq >> 8, b.q256 & 0xFF, b.q256 >> 8, g & 0xFF, g >> 8, b.type, 0, s.slot, 0], 27);
        return this.reply(0x4B, out);
      }
      return;
    }
    if (d[0] === 0x01 && d[1] === 0x09) {
      const i = d[4]; const b = s.bands[i]; if (!b) return;
      b.bq = d.slice(7, 27);
      b.freq = d[27] | (d[28] << 8); b.q256 = d[29] | (d[30] << 8);
      let g = d[31] | (d[32] << 8); if (g > 32767) g -= 65536; b.gain256 = g; b.type = d[33];
    } else if (d[0] === 0x01 && d[1] === 0x03) s.preamp = (d[4] << 24) >> 24;
  }

  fiioFrame(id, d) {
    const f = this.fi, cmd = d[4], len = d[5], data = Array.from(d.slice(6, 6 + len));
    const bank = f.banks[f.active];
    const get = d[0] === 0xBB;
    const out = (bytes) => {
      const body = [get ? 0xBB : 0xAA, get ? 0x0B : 0x0A, 0, d[3], cmd, bytes.length, ...bytes];
      this.reply(id, [...body, crc8Maxim(body), 0xEE]);
    };
    if (get) {
      if (cmd === 0x16) return out([f.active]);
      if (cmd === 0x18) return out([bank.count]);
      if (cmd === 0x17) return out([(bank.preamp10 >> 8) & 0xFF, bank.preamp10 & 0xFF]);
      if (cmd === 0x15) { const b = bank.bands[data[0]]; if (!b) return; return out([data[0], (b.gain10 >> 8) & 0xFF, b.gain10 & 0xFF, b.freq >> 8, b.freq & 0xFF, b.q100 >> 8, b.q100 & 0xFF, b.type]); }
      if (cmd === 0x30) {
        const s = this.dev.slots; const sorted = [...s.user].sort((a, b) => a - b);
        const slot = s.names === 'slot' ? data[0] : sorted[data[0]];
        const name = [...(f.names[slot] || '')].map(c => c.charCodeAt(0));
        while (name.length < 9) name.push(0);
        return out([data[0], ...name]);
      }
      return;
    }
    if (cmd === 0x16) { if (f.banks[data[0]]) f.active = data[0]; }
    else if (cmd === 0x17) bank.preamp10 = ((data[0] << 8) | data[1]) << 16 >> 16;
    else if (cmd === 0x18) bank.count = Math.max(data[0], this.dev.fixedBandCount ? this.dev.bands : 0);
    else if (cmd === 0x15) { const b = bank.bands[data[0]]; if (b) Object.assign(b, { gain10: ((data[1] << 8) | data[2]) << 16 >> 16, freq: (data[3] << 8) | data[4], q100: (data[5] << 8) | data[6], type: data[7] }); }
    else if (cmd === 0x30) {
      const s = this.dev.slots; const sorted = [...s.user].sort((a, b) => a - b);
      const slot = s.names === 'slot' ? data[0] : sorted[data[0]];
      f.names[slot] = String.fromCharCode(...data.slice(1).filter(x => x));
    } else if (cmd === 0x19) { setTimeout(() => this.onInput(id, Uint8Array.from([0x00, 0xEE, 0x00, d[3], 0x00])), 20); return; }
    if (this.dev.consumeEchoes) this.reply(id, Array.from(d.slice(0, 8 + len)));
  }
}
