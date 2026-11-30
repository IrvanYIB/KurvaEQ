// The Android bridge contract (window.ContourAndroid <-> AndroidTransport), driven by a fake bridge
// that forwards to the simulator exactly as UsbHidBridge.kt does (hex strings, report ID first).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DEVICES } from '../src/devices.js';
import { AndroidTransport, Link, outputSizesFromDescriptor } from '../src/transport.js';
import { SimTransport } from '../src/sim.js';
import { FiioSession } from '../src/fiio.js';

const toHex = a => Array.from(a, b => b.toString(16).padStart(2, '0')).join('');
const fromHex = s => Uint8Array.from(s.match(/../g).map(x => parseInt(x, 16)));

test('report descriptor parser finds output report sizes', () => {
  // Report ID 7, Output: size 8, count 63 ; Report ID 0x4B Output size 8 count 63
  const d = [0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x07, 0x75, 0x08, 0x95, 0x3F, 0x09, 0x01, 0x91, 0x02, 0x85, 0x4B, 0x95, 0x3F, 0x09, 0x02, 0x91, 0x02, 0xC0];
  assert.deepEqual(outputSizesFromDescriptor(d), { 7: 63, 0x4B: 63 });
});

test('Android bridge round trip on a simulated KA15', async () => {
  const dev = DEVICES.find(d => d.id === 'fiio-ka15');
  const sim = new SimTransport(dev);
  const calls = [];
  globalThis.window = globalThis;
  window.ContourAndroid = {
    listDevices: () => JSON.stringify([{ id: '/dev/bus/usb/001/002', vid: dev.vid, pid: dev.pid, productName: 'FIIO KA15' }]),
    open: (id, cb, opts) => { calls.push(JSON.parse(opts)); setTimeout(() => window[cb](JSON.stringify({ ok: true, vid: dev.vid, pid: dev.pid, productName: 'FIIO KA15', maxPacket: 64, descriptor: '' })), 5); },
    send: (rid, hex) => { sim.send(rid, fromHex(hex)); return ''; },
    setAudioStream: on => calls.push({ audio: on }), close: () => {},
  };
  sim.onInput = (id, d) => window.__contourInput(id, toHex(d));
  assert.equal(AndroidTransport.list().length, 1);
  const { transport, dev: found } = await AndroidTransport.connect('/dev/bus/usb/001/002');
  assert.equal(found.id, 'fiio-ka15');
  assert.deepEqual(calls[0], { reportId: 7, needsAudioStream: true });
  assert.equal(transport.info.outSize(7), 63);
  const s = new FiioSession(found, new Link(transport));
  const r = await s.write({ preampMode: 'auto', preamp: 0, bands: [{ type: 'PK', freq: 1000, gain: -3, q: 1.5, enabled: true }] }, 8);
  assert.ok(r.ok);
  assert.equal(r.state.slot, 8);
});
