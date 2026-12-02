// Protocol tests against Contour's reference captures (test/vectors, from github.com/Chronosauros/contour, Apache-2.0).
// Run: node --test test/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import * as WP from '../src/walkplay.js';
import * as FI from '../src/fiio.js';
import { DEVICES } from '../src/devices.js';
import { Link } from '../src/transport.js';
import { SimTransport } from '../src/sim.js';
import { parseApo, toApo, parseFr } from '../src/codecs.js';
import { autoEq, makeTarget } from '../src/autoeq.js';
import { eqCurve, logGrid, autoPreamp } from '../src/dsp.js';

const V = f => readFileSync(new URL('./vectors/' + f, import.meta.url), 'utf8');
const hex = a => Array.from(a, b => b.toString(16).padStart(2, '0')).join(' ');
const dev = id => DEVICES.find(d => d.id === id);

test('WalkPlay biquad bytes equal the Protocol Micro\'s stored bytes (96 kHz design)', () => {
  const backup = JSON.parse(V('device-backup-2026-09-25.json'));
  for (const f of backup.filters) {
    const r = f.raw;
    const bytes = WP.computeIir(r.freq, r.gain_x256 / 256, r.q_x256 / 256, r.type, 96000);
    assert.equal(hex(bytes), r.biquad_hex, `band ${f.index}`);
  }
});

test('WalkPlay write + commit reports reproduce walkplay.py dry run byte for byte', () => {
  const backup = JSON.parse(V('device-backup-2026-09-25.json'));
  const tx = V('dry-run-devicepeq.log').split('\n').filter(l => l.includes('TX')).map(l => l.split('not sent) ')[1].trim());
  const mk = (mod) => backup.filters.map(f => ({ index: f.index, freq: f.raw.freq, gain: (f.index === 0 && mod ? -0.5 : f.raw.gain_x256 / 256), q: f.raw.q_x256 / 256, code: f.raw.type, qScale: 1, rate: 96000, wrap: false }));
  const micro = { ...dev('crinear-protocol-micro') };
  const steps = [...WP.writeSteps(micro, { bands: mk(true), preamp: 0 }, 0), ...WP.writeSteps(micro, { bands: mk(false), preamp: 0 }, 0)];
  assert.equal(steps.length, tx.length);
  steps.forEach((s, i) => assert.equal('4b ' + hex(s.data), tx[i], `report ${i}`));
});

test('FiiO frames, sequence and CRC-8/MAXIM match the KA15 capture', () => {
  const c = new FI.FiioCodec(dev('fiio-ka15'));
  assert.equal(hex(c.query(FI.NAME, [0])), 'bb 0b 00 00 30 01 00 d7 ee');
  c.seq = 0x03; assert.equal(hex(c.query(FI.SLOT)), 'bb 0b 00 03 16 00 2d ee');
  c.seq = 0x1d; assert.equal(hex(c.set(FI.SLOT, [7])), 'aa 0a 00 1d 16 01 07 45 ee');
  c.seq = 0x13; assert.equal(hex(c.set(FI.BAND, [0, 0x00, 0x2a, 0x00, 0x14, 0x00, 0x3c, 0])), 'aa 0a 00 13 15 08 00 00 2a 00 14 00 3c 00 71 ee');
  c.seq = 0x22; assert.equal(hex(c.set(FI.SAVE, [7])), 'aa 0a 00 22 19 01 07 c8 ee');
});

test('FiiO plan: KA15 registers (gain tenths, Q x sqrt2 on shelves, preamp +12 offset, padded to 10)', () => {
  const d = dev('fiio-ka15');
  const p = FI.plan(d, { preampMode: 'manual', preamp: -12, bands: [
    { type: 'PK', freq: 20, gain: 4.2, q: 0.6 }, { type: 'LS', freq: 105, gain: 3, q: 0.7 },
  ] }, 7);
  assert.equal(p.preamp10, 0);
  assert.deepEqual(p.bands[0], { index: 0, gain10: 42, freq: 20, q100: 60, type: 0 });
  assert.equal(p.bands[1].q100, 99); // 0.7 x sqrt2 = 0.99
  assert.equal(p.bands.length, 10);
  assert.deepEqual(p.bands[9], { index: 9, gain10: 0, freq: 100, q100: 100, type: 0 });
});

test('Micro HIGH SHELF goes out as an inverted LOW SHELF plus preamp, same curve', () => {
  const d = dev('crinear-protocol-micro');
  const prof = { preampMode: 'manual', preamp: -6, bands: [{ type: 'HS', freq: 8000, gain: 4, q: 0.7 }] };
  const p = WP.plan(d, prof);
  assert.equal(p.bands[0].code, 1); assert.equal(p.bands[0].gain, -4); assert.equal(p.preamp, -2);
  const g = logGrid(64);
  const a = eqCurve([{ type: 'HS', freq: 8000, gain: 4, q: 0.7 }], g, 'slope');
  const b = eqCurve([{ type: 'LS', freq: 8000, gain: -4, q: 0.7 }], g, 'slope');
  a.forEach((v, i) => assert.ok(Math.abs(v - (b[i] + 4)) < 1e-6));
});

async function roundTrip(d) {
  const t = new SimTransport(d), link = new Link(t);
  const s = d.family === 'walkplay' ? new WP.WalkPlaySession(d, link) : new FI.FiioSession(d, link);
  const types = Object.keys(d.types).filter(x => x === 'PK' || x === 'LS');
  const prof = { preampMode: 'auto', preamp: 0, bands: [
    { type: 'LS', freq: 105, gain: 5, q: 0.7, enabled: true }, { type: 'PK', freq: 3000, gain: -3.5, q: 2, enabled: true }, { type: 'PK', freq: 6500, gain: 2, q: 4, enabled: true },
  ].filter(b => types.includes(b.type)).slice(0, d.bands) };
  const slot = d.family === 'fiio' ? d.slots.user[d.slots.user.length - 1] : undefined;
  const r = d.family === 'walkplay' ? await s.write(prof) : await s.write(prof, slot);
  return { r, prof, s };
}

for (const d of DEVICES) {
  test(`simulated send + verify: ${d.name}`, async () => {
    const { r, prof, s } = await roundTrip(d);
    if (d.disconnectOnSave) { assert.ok(r.pending); return; }
    assert.ok(r.ok, JSON.stringify(r.problems));
    const back = d.family === 'walkplay' ? WP.toProfile(d, await s.read()) : FI.toProfile(d, await s.read());
    assert.equal(back.bands.length, prof.bands.length);
    back.bands.forEach((b, i) => { assert.equal(b.freq, prof.bands[i].freq); assert.ok(Math.abs(b.gain - prof.bands[i].gain) < 0.11); assert.ok(Math.abs(b.q - prof.bands[i].q) < 0.02, `${b.q} vs ${prof.bands[i].q}`); });
  });
}

test('APO / AutoEQ text: parse, two-channel picks the first, export round trip', () => {
  const a = parseApo(V('autoeq-parametric.txt'));
  assert.equal(a.preamp, -6.3); assert.equal(a.bands.length, 5); assert.equal(a.bands[0].type, 'LS'); assert.equal(a.bands[4].type, 'HS');
  const two = parseApo(V('squig-two-channel.txt'));
  assert.equal(two.preamp, -4.2); assert.equal(two.bands[3].enabled, false);
  const again = parseApo(toApo({ ...a, preampMode: 'manual' }));
  assert.deepEqual(again.bands.map(b => [b.type, b.freq, b.gain]), a.bands.map(b => [b.type, Math.round(b.freq), b.gain]));
});

test('AutoEQ brings a synthetic measurement close to the target', () => {
  const d = dev('crinear-protocol-max');
  const target = makeTarget('c', 6, -0.6);
  const meas = target.map(([f, v]) => [f, v + 5 * Math.exp(-((Math.log2(f / 3000)) ** 2) / 0.2) - 4 / (1 + (f / 120) ** 2) + 3 * Math.exp(-((Math.log2(f / 8000)) ** 2) / 0.05)]);
  const r = autoEq(d, meas, target, { maxBoost: 6 });
  assert.ok(r.rms < 1.0, 'rms ' + r.rms);
  assert.ok(r.bands.length <= d.bands);
});

test('auto preamp never lets the curve go above 0 dB', () => {
  const bands = [{ type: 'PK', freq: 1000, gain: 6.3, q: 1, enabled: true }];
  assert.equal(autoPreamp(bands), -6.3);
});

test('readSlots imports every requested USER slot and restores the active one', async () => {
  for (const id of ['fiio-ka15', 'snowsky-melody', 'fiio-k13-r2r']) {
    const d = dev(id);
    const t = new SimTransport(d), link = new Link(t);
    const s = new FI.FiioSession(d, link);
    const [a, b, c] = d.slots.user;
    const prof = g => ({ preampMode: 'manual', preamp: -6, bands: [{ type: 'PK', freq: 1000, gain: g, q: 1, enabled: true }] });
    await s.write(prof(-2), a); await s.write(prof(-4), b); await s.write(prof(-6), c);
    await s.select(b);
    const got = await s.readSlots([a, c]);
    assert.deepEqual(got.map(x => x.slot), [a, c], id);
    assert.deepEqual(got.map(x => FI.toProfile(d, x.state).bands[0].gain), [-2, -6], id);
    assert.equal(t.fi.active, b, `${id}: active slot restored`);
  }
});

test('readSlots refuses to label data when the DAC changes slot mid-read', async () => {
  const d = dev('fiio-ka15');
  const t = new SimTransport(d), link = new Link(t);
  const s = new FI.FiioSession(d, link);
  const [a, b, c] = d.slots.user;
  const prof = g => ({ preampMode: 'manual', preamp: -6, bands: [{ type: 'PK', freq: 1000, gain: g, q: 1, enabled: true }] });
  await s.write(prof(-2), a); await s.write(prof(-4), b); await s.write(prof(-6), c);
  await s.select(b);
  // Someone presses the DAC's EQ button: right after the app selects slot c, the first band
  // query lands while the DAC has already moved on to slot a.
  const send = t.send.bind(t);
  let armed = false;
  t.send = async (id, f) => {
    if (f[0] === 0xAA && f[4] === FI.SLOT && f[6] === c) armed = true;
    else if (armed && f[0] === 0xBB && f[4] === FI.BAND) { armed = false; t.fi.active = a; }
    return send(id, f);
  };
  let got = null, err = null;
  try { got = await s.readSlots([c]); } catch (e) { err = e; }
  assert.equal(got, null, `imported ${JSON.stringify(got?.map(x => [x.slot, FI.toProfile(d, x.state).bands[0]?.gain]))} instead of stopping`);
  assert.match(err.message, /slot/i);
  assert.equal(t.fi.active, b, 'original slot restored');
});
