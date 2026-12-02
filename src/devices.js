// Device catalog. Values are taken from Contour's device records (devices/*.json, Apache-2.0,
// github.com/Chronosauros/contour) which in turn build on devicePEQ (0BSD, Jerome O'Flaherty).
// Every DAC below keeps its EQ inside the dongle, so it plays on any phone / PC it is plugged into.

const SQRT2 = Math.SQRT2;

const WP_FLAT_10 = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000].map(f => ({ freq: f, q: 182 / 256 }));
const WP_FLAT_8 = [31, 62, 125, 250, 500, 1000, 2000, 4000].map(f => ({ freq: f, q: 0.75 }));

const FIIO_LABELS = { 0: 'Jazz', 1: 'Pop', 2: 'Rock', 3: 'Dance', 4: 'R&B', 5: 'Classic', 6: 'Hip-hop' };

function walkplay(o) {
  return {
    family: 'walkplay', vid: 0x3302, reportId: 0x4B, freq: [20, 20000], qReg: [0.1, 10],
    shelfQScale: 1, peakQScale: 1, coefRate: 96000, wrapQ30: false, writeSequence: 'devicepeq',
    preamp: { min: -30, max: 0, whole: true, offset: 0, writable: true },
    slots: { user: [0], labels: { 0: 'Custom' }, picker: false, names: 'none' },
    flat: o.bands === 8 ? WP_FLAT_8 : WP_FLAT_10, ...o,
  };
}

function fiio(o) {
  return {
    family: 'fiio', vid: 0x2972, reportId: 7, freq: [20, 20000], qReg: [0.1, 10], bands: 10,
    shelfQScale: 1, peakQScale: 1, shelfForm: 'q', fixedBandCount: true,
    consumeEchoes: false, checksum: false, snowsky: false, needsAudioStream: false,
    writeGapMs: 0, afterSaveMs: 800, disconnectOnSave: false, bypassPreampAnswersAsCount: false, ...o,
  };
}

export const DEVICES = [
  walkplay({
    id: 'crinear-protocol-micro', name: 'CrinEar Protocol Micro', pid: 0xC20F, bands: 8, gain: [-10, 10],
    types: { PK: 2, LS: 1, HS: 1, LP: 4, HP: 5 }, emulation: 'micro-hs-as-ls', shelfForm: 'slope', coefRate: 93750,
    note: 'High shelf is sent as an inverted low shelf plus preamp (as Contour does).',
  }),
  walkplay({
    id: 'crinear-protocol-max', name: 'CrinEar Protocol Max', pid: 0x43CC, bands: 10, gain: [-12, 12],
    types: { PK: 2, LS: 1, HS: 3, LP: 4, HP: 5 }, shelfQScale: SQRT2, shelfForm: 'q', wrapQ30: true,
  }),
  walkplay({
    id: 'trn-black-pearl', name: 'TRN Black Pearl', pid: 0x43E8, productNames: ['TE-C'], bands: 10, gain: [-10, 10],
    types: { PK: 2, LS: 1, HS: 3 }, shelfQScale: SQRT2, shelfForm: 'q', writeSequence: 'trn', bandLen: 0x21,
    note: 'Only detected while headphones are plugged in.',
  }),
  walkplay({
    id: 'tanchjim-space-ii', name: 'TANCHJIM SPACE II', pid: 0x4381, bands: 10, gain: [-12, 12],
    types: { PK: 2, LS: 1, HS: 3, LP: 4, HP: 5 }, shelfForm: 'q',
  }),
  walkplay({
    id: 'epz-tp65', name: 'EPZ TP65', pid: 0x4325, bands: 10, gain: [-10, 10],
    types: { PK: 2, LS: 1, HS: 3 }, shelfForm: 'q', writeSequence: 'tp65',
    preamp: { min: 0, max: 0, whole: true, offset: 0, writable: false },
    note: 'Preamp is not written (only bands + RAM apply are proven on this unit).', experimental: true,
  }),
  walkplay({
    id: 'moondrop-echo-a', name: 'Moondrop Echo-A', pid: 0x12C5, bands: 8, gain: [-10, 10],
    types: { PK: 2, LS: 1, HS: 1, LP: 4, HP: 5 }, emulation: 'micro-hs-as-ls', shelfForm: 'slope', coefRate: 93750,
    experimental: true,
  }),

  fiio({
    id: 'fiio-ka15', name: 'FiiO KA15', pid: 0x0104, altPids: [0x0103], productNames: ['FIIO KA15'], gain: [-12, 12],
    types: { PK: 0, LS: 1, HS: 2, BP: 3, LP: 4, HP: 5, AP: 6 }, shelfQScale: SQRT2,
    preamp: { min: -24, max: 0, whole: true, offset: 12, writable: true },
    slots: { user: [7, 8, 9], labels: { ...FIIO_LABELS, 7: 'USER1', 8: 'USER2', 9: 'USER3', 10: 'Close EQ' }, bypass: 10, picker: true, names: 'index', nameLength: 7 },
    consumeEchoes: true, checksum: true, needsAudioStream: true, afterSaveMs: 2000,
    note: 'On Android the KA15 only answers while audio streams (the app plays silence automatically).', noteScope: 'android',
  }),
  fiio({
    id: 'fiio-k13-r2r', name: 'FiiO K13 R2R', pid: 0x0120, gain: [-24, 12],
    types: { PK: 0, LS: 1, HS: 2, BP: 3, LP: 4, HP: 5, AP: 6 }, peakQScale: SQRT2,
    preamp: { min: -24, max: 12, whole: false, offset: 0, writable: true },
    slots: { user: [160, 161, 162, 163, 164, 165, 166, 167, 168, 169], labels: { ...FIIO_LABELS, 8: 'Retro', 9: 'sDamp-1', 10: 'sDamp-2', 160: 'USER1', 161: 'USER2', 162: 'USER3', 163: 'USER4', 164: 'USER5', 165: 'USER6', 166: 'USER7', 167: 'USER8', 168: 'USER9', 169: 'USER10', 240: 'BYPASS' }, bypass: 240, picker: true, names: 'none' },
    writeGapMs: 300,
  }),
  fiio({
    id: 'snowsky-melody', name: 'SnowSky Melody', pid: 0x0126, gain: [-12, 12],
    types: { PK: 0, LS: 1, HS: 2, BP: 3, LP: 4, HP: 5, AP: 6 }, shelfQScale: SQRT2,
    preamp: { min: -24, max: 0, whole: true, offset: 12, writable: true },
    slots: { user: [160, 161, 162], labels: { ...FIIO_LABELS, 160: 'USER1', 161: 'USER2', 162: 'USER3', 240: 'Close EQ' }, bypass: 240, picker: true, names: 'slot', nameLength: 8 },
    consumeEchoes: true, snowsky: true,
  }),
  fiio({
    id: 'snowsky-tiny-a', name: 'SnowSky Tiny A', pid: 0x0147, gain: [-12, 12],
    types: { PK: 0, LS: 1, HS: 2, BP: 3, LP: 4, HP: 5, AP: 6 }, shelfQScale: SQRT2,
    preamp: { min: -12, max: 12, whole: true, offset: 0, writable: true },
    slots: { user: [160, 161, 162], labels: { ...FIIO_LABELS, 160: 'USER1', 161: 'USER2', 162: 'USER3', 240: 'Close EQ' }, bypass: 240, picker: true, names: 'slot', nameLength: 8 },
    consumeEchoes: true, snowsky: true,
  }),
  fiio({
    id: 'fiio-jiezi', name: 'FiiO JadeAudio JIEZI', pid: 0x0151, gain: [-12, 12],
    types: { PK: 0, LS: 1, HS: 2, BP: 3, LP: 4, HP: 5, AP: 6 }, shelfQScale: SQRT2,
    preamp: { min: -12, max: 12, whole: true, offset: 0, writable: true },
    slots: { user: [160, 161, 162], labels: { ...FIIO_LABELS, 160: 'USER1', 161: 'USER2', 162: 'USER3', 240: 'Close EQ' }, bypass: 240, picker: true, names: 'slot', nameLength: 8 },
    consumeEchoes: true, snowsky: true,
  }),
  fiio({
    id: 'snowsky-retro-nano', name: 'SnowSky RETRO NANO', vid: 0x0A12, pid: 0x4007, gain: [-12, 12], qReg: [0.25, 8],
    types: { PK: 0, LS: 1, HS: 2, LP: 4, HP: 5 },
    preamp: { min: -12, max: 12, whole: true, offset: 0, writable: true },
    slots: { user: [160, 161, 162], labels: { ...FIIO_LABELS, 8: 'Retro', 9: 'sDamp-1', 10: 'sDamp-2', 11: 'Close EQ', 160: 'USER1', 161: 'USER2', 162: 'USER3' }, bypass: 11, picker: true, names: 'none' },
    writeGapMs: 150, bypassPreampAnswersAsCount: true,
  }),
  fiio({
    id: 'fiio-ja11', name: 'FiiO JadeAudio JA11', pid: 0x0102, reportId: 2, bands: 5, gain: [-12, 12],
    types: { PK: 0, LS: 1, HS: 2, LP: 4, HP: 5 },
    preamp: { min: -24, max: 0, whole: false, offset: 12, writable: true },
    slots: { user: [3], labels: { 0: 'Vocal', 1: 'Classic', 2: 'Bass', 3: 'USER1', 4: 'Close EQ' }, bypass: 4, picker: false, names: 'none' },
    writeGapMs: 200, disconnectOnSave: true,
    note: 'The JA11 drops off USB after saving; plug it back in and read the DAC to verify.',
  }),
];

export const TYPE_NAMES = { PK: 'PEAK', LS: 'LOW SHELF', HS: 'HIGH SHELF', LP: 'LOW PASS', HP: 'HIGH PASS', BP: 'BAND PASS', AP: 'ALL PASS' };
export const isShelf = t => t === 'LS' || t === 'HS';
export const isPass = t => t === 'LP' || t === 'HP' || t === 'BP' || t === 'AP';

/** Intended-domain Q range of a band type on [dev] (register range / the DAC's measured Q scale). */
export function qRange(dev, type) {
  const scale = isShelf(type) ? dev.shelfQScale : type === 'PK' ? dev.peakQScale : 1;
  return [Math.ceil(dev.qReg[0] / scale * 1000) / 1000, Math.floor(dev.qReg[1] / scale * 1000) / 1000];
}

export function qScale(dev, type) {
  return isShelf(type) ? dev.shelfQScale : type === 'PK' ? dev.peakQScale : 1;
}

export function findDevice(vid, pid, productName) {
  const hits = DEVICES.filter(d => d.vid === vid && (d.pid === pid || (d.altPids || []).includes(pid)));
  if (hits.length <= 1) {
    const d = hits[0];
    if (d && d.altPids && d.altPids.includes(pid) && d.productNames && productName && !d.productNames.includes(productName)) return null;
    return d || null;
  }
  return hits.find(d => (d.productNames || []).includes(productName)) || hits[0];
}

export function hidFilters() {
  const f = [];
  for (const d of DEVICES) {
    f.push({ vendorId: d.vid, productId: d.pid });
    for (const p of d.altPids || []) f.push({ vendorId: d.vid, productId: p });
  }
  return f;
}

/** Problems that would stop a send of [profile] to [dev] (empty = OK). */
export function profileIssues(dev, profile) {
  const out = [];
  const bands = profile.bands.filter(b => b.enabled !== false);
  if (bands.length > dev.bands) out.push(`${dev.name} has ${dev.bands} bands; this profile uses ${bands.length}.`);
  bands.forEach((b, i) => {
    const n = `Band ${i + 1}`;
    if (!(b.type in dev.types)) out.push(`${n}: ${TYPE_NAMES[b.type]} is not supported by ${dev.name}.`);
    if (b.freq < dev.freq[0] || b.freq > dev.freq[1]) out.push(`${n}: frequency outside ${dev.freq[0]}–${dev.freq[1]} Hz.`);
    if (!isPass(b.type) && (b.gain < dev.gain[0] || b.gain > dev.gain[1])) out.push(`${n}: gain outside ${dev.gain[0]} to +${dev.gain[1]} dB.`);
    const [qa, qb] = qRange(dev, b.type);
    if (b.q < qa - 1e-9 || b.q > qb + 1e-9) out.push(`${n}: Q outside ${qa}–${qb}.`);
  });
  return out;
}
