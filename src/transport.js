// Transports: WebHID (Chrome/Edge/Electron), the Android USB-host bridge, and a built-in simulator.
// Every transport exposes: info {vid,pid,productName,outSize(reportId)}, send(reportId, Uint8Array), close(),
// and calls this.onInput(reportId, Uint8Array) for every input report (report ID stripped).
import { hidFilters, findDevice } from './devices.js';

const hex = a => Array.from(a, b => b.toString(16).padStart(2, '0')).join(' ');
export { hex };

/** Serialises requests and matches replies; shared by every protocol session. */
export class Link {
  constructor(transport, log = () => {}) {
    this.t = transport; this.log = log; this.waiters = []; this.queue = Promise.resolve(); this.recent = [];
    transport.onInput = (id, d) => this.input(id, d);
  }
  input(id, d) {
    this.log('RX', id, d);
    this.recent.push({ id, d, t: performance.now() });
    if (this.recent.length > 32) this.recent.shift();
    for (const w of this.waiters) if (!w.done && w.match(id, d)) { w.done = true; w.resolve(d); }
    this.waiters = this.waiters.filter(w => !w.done);
  }
  sleep(ms) { return new Promise(r => setTimeout(r, ms)); }
  pad(id, data) {
    const n = this.t.info.outSize ? this.t.info.outSize(id) : 0;
    if (!n || data.length >= n) return data;
    const out = new Uint8Array(n); out.set(data); return out;
  }
  async send(id, data) {
    const d = this.pad(id, data);
    this.log('TX', id, d);
    await this.t.send(id, d);
  }
  /** Wait until no input arrived for [quietMs] (max 1 s). */
  async drain(id, quietMs = 5) {
    const end = performance.now() + 1000;
    while (performance.now() < end) {
      const last = this.recent.length ? this.recent[this.recent.length - 1].t : 0;
      if (performance.now() - last >= quietMs) return;
      await this.sleep(quietMs);
    }
  }
  request(id, data, match, timeout = 600) {
    const run = () => new Promise((resolve, reject) => {
      const w = { match, done: false, resolve: v => { clearTimeout(timer); resolve(v); } };
      const timer = setTimeout(() => { w.done = true; reject(new Error('Request timeout: the DAC did not answer')); }, timeout);
      this.waiters.push(w);
      this.send(id, data).catch(e => { w.done = true; clearTimeout(timer); reject(e); });
    });
    const p = this.queue.then(run, run);
    this.queue = p.catch(() => {});
    return p;
  }
}

// ---- HID report descriptor: output report sizes per report ID -------------------------------------------
export function outputSizesFromDescriptor(bytes) {
  const sizes = {};
  let i = 0, rid = 0, rsize = 0, rcount = 0;
  while (i < bytes.length) {
    const p = bytes[i];
    if (p === 0xFE) { i += 3 + bytes[i + 1]; continue; }
    const len = [0, 1, 2, 4][p & 3];
    let v = 0; for (let k = 0; k < len; k++) v |= bytes[i + 1 + k] << (8 * k);
    const tag = p & 0xFC;
    if (tag === 0x84) rid = v; else if (tag === 0x74) rsize = v; else if (tag === 0x94) rcount = v;
    else if (tag === 0x90) sizes[rid] = (sizes[rid] || 0) + rsize * rcount / 8; // Output main item
    i += 1 + len;
  }
  return sizes;
}

// ---- WebHID -----------------------------------------------------------------------------------------------
export class WebHidTransport {
  static available() { return typeof navigator !== 'undefined' && !!navigator.hid; }

  /** Pick the HIDDevice (one per HID interface) that carries the protocol's report. */
  static pick(devices) {
    for (const h of devices) {
      const dev = findDevice(h.vendorId, h.productId, h.productName);
      if (!dev) continue;
      const has = (h.collections || []).some(c => (c.outputReports || []).some(r => r.reportId === dev.reportId));
      if (has) return { h, dev };
    }
    for (const h of devices) { const dev = findDevice(h.vendorId, h.productId, h.productName); if (dev) return { h, dev }; }
    return null;
  }

  static async request() {
    const list = await navigator.hid.requestDevice({ filters: hidFilters() });
    return WebHidTransport.fromList(list);
  }
  static async granted() {
    const list = (await navigator.hid.getDevices()).filter(h => findDevice(h.vendorId, h.productId, h.productName));
    return list.length ? WebHidTransport.fromList(list) : null;
  }
  static async fromList(list) {
    // request() returns only the chosen interface; add siblings already granted for the same device.
    const all = [...list, ...(await navigator.hid.getDevices()).filter(g => list.some(l => l.vendorId === g.vendorId && l.productId === g.productId) && !list.includes(g))];
    const hit = WebHidTransport.pick(all);
    if (!hit) return null;
    const t = new WebHidTransport(hit.h);
    await t.open();
    return { transport: t, dev: hit.dev };
  }

  constructor(h) {
    this.h = h; this.onInput = () => {};
    const sizes = {};
    for (const c of h.collections || []) for (const r of c.outputReports || []) {
      sizes[r.reportId] = (r.items || []).reduce((s, it) => s + it.reportSize * it.reportCount, 0) / 8;
    }
    this.info = { vid: h.vendorId, pid: h.productId, productName: h.productName, outSize: id => sizes[id] || 0, kind: 'WebHID' };
    this.handler = e => this.onInput(e.reportId, new Uint8Array(e.data.buffer, e.data.byteOffset, e.data.byteLength).slice());
  }
  async open() { if (!this.h.opened) await this.h.open(); this.h.addEventListener('inputreport', this.handler); }
  async send(id, data) { await this.h.sendReport(id, data); }
  async close() { this.h.removeEventListener('inputreport', this.handler); try { await this.h.close(); } catch {} }
}

// ---- Android USB-host bridge (window.ContourAndroid, see the Android project) -----------------------------
const fromHex = s => Uint8Array.from((s.match(/../g) || []).map(x => parseInt(x, 16)));
const toHex = a => Array.from(a, b => b.toString(16).padStart(2, '0')).join('');

export class AndroidTransport {
  static available() { return typeof window !== 'undefined' && !!window.ContourAndroid; }

  static list() { return JSON.parse(window.ContourAndroid.listDevices() || '[]').filter(d => findDevice(d.vid, d.pid, d.productName)); }

  /** Ask Android for USB permission (async; resolves when granted). */
  static connect(deviceId) {
    return new Promise((resolve, reject) => {
      const cb = '__contourPerm' + Date.now();
      window[cb] = res => {
        delete window[cb];
        const r = JSON.parse(res);
        if (!r.ok) return reject(new Error(r.error || 'USB permission denied'));
        const dev = findDevice(r.vid, r.pid, r.productName);
        const t = new AndroidTransport(r, dev);
        resolve({ transport: t, dev });
      };
      const d = findDeviceById(deviceId);
      window.ContourAndroid.open(deviceId, cb, JSON.stringify({ reportId: d ? d.reportId : 0, needsAudioStream: !!(d && d.needsAudioStream) }));
    });
  }

  constructor(r, dev) {
    this.onInput = () => {};
    const sizes = r.descriptor ? outputSizesFromDescriptor(fromHex(r.descriptor)) : {};
    this.info = { vid: r.vid, pid: r.pid, productName: r.productName, outSize: id => sizes[id] || (r.maxPacket ? r.maxPacket - 1 : 0), kind: 'Android USB' };
    window.__contourInput = (id, h) => this.onInput(id, fromHex(h));
    window.__contourDetached = () => this.onDetach && this.onDetach();
    if (dev && dev.needsAudioStream) window.ContourAndroid.setAudioStream(true);
  }
  async send(id, data) {
    const err = window.ContourAndroid.send(id, toHex(data));
    if (err) throw new Error(err);
  }
  async close() { try { window.ContourAndroid.setAudioStream(false); window.ContourAndroid.close(); } catch {} }
}

function findDeviceById(id) {
  try { const d = AndroidTransport.list().find(x => x.id === id); return d && findDevice(d.vid, d.pid, d.productName); } catch { return null; }
}
