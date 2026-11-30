// Text formats: Equalizer APO / AutoEQ parametric text, generic JSON, frequency-response CSV.

const TYPE_FROM_APO = { PK: 'PK', PEQ: 'PK', LS: 'LS', LSC: 'LS', LSQ: 'LS', HS: 'HS', HSC: 'HS', HSQ: 'HS', LP: 'LP', LPQ: 'LP', HP: 'HP', HPQ: 'HP', BP: 'BP', AP: 'AP', NO: null };
const TYPE_TO_APO = { PK: 'PK', LS: 'LSC', HS: 'HSC', LP: 'LPQ', HP: 'HPQ', BP: 'BP', AP: 'AP' };

/** Parse Equalizer APO / AutoEQ / squig.link text. Two-channel files: the first channel is used. */
export function parseApo(text) {
  const lines = text.split(/\r?\n/);
  const out = { bands: [], preamp: 0, preampMode: 'manual', channels: 0 };
  let channel = null, skipping = false, sawPreamp = false;
  for (const raw of lines) {
    const line = raw.replace(/#.*$/, '').trim();
    if (!line) continue;
    const ch = line.match(/^Channel\s*:\s*(.+)$/i);
    if (ch) { out.channels++; if (channel === null) channel = ch[1]; else skipping = true; continue; }
    if (skipping) continue;
    const pre = line.match(/^Preamp\s*:\s*([-+]?\d*\.?\d+)\s*dB/i);
    if (pre) { if (!sawPreamp) { out.preamp = parseFloat(pre[1]); sawPreamp = true; } continue; }
    const f = line.match(/^Filter\s*\d*\s*:\s*(ON|OFF)\s+([A-Z]+)\s+(.*)$/i);
    if (!f) continue;
    const type = TYPE_FROM_APO[f[2].toUpperCase()];
    if (!type) continue;
    const rest = f[3];
    const fc = rest.match(/Fc\s*([\d.]+)\s*Hz/i), g = rest.match(/Gain\s*([-+]?[\d.]+)\s*dB/i), q = rest.match(/Q\s*([\d.]+)/i);
    if (!fc) continue;
    let qv = q ? parseFloat(q[1]) : (type === 'LS' || type === 'HS' ? 0.707 : 0.707);
    out.bands.push({ type, freq: parseFloat(fc[1]), gain: g ? parseFloat(g[1]) : 0, q: qv, enabled: f[1].toUpperCase() === 'ON' });
  }
  if (!out.bands.length) throw new Error('Tidak ada baris "Filter N: ON PK Fc … Hz Gain … dB Q …" yang dikenali.');
  return out;
}

export function toApo(profile, preampDb) {
  const lines = [`Preamp: ${(preampDb ?? profile.preamp).toFixed(1)} dB`];
  profile.bands.forEach((b, i) => {
    const t = TYPE_TO_APO[b.type];
    const gain = b.type === 'LP' || b.type === 'HP' || b.type === 'BP' || b.type === 'AP' ? '' : ` Gain ${b.gain.toFixed(1)} dB`;
    lines.push(`Filter ${i + 1}: ${b.enabled === false ? 'OFF' : 'ON'} ${t} Fc ${Math.round(b.freq)} Hz${gain} Q ${(+b.q).toFixed(2)}`);
  });
  return lines.join('\n') + '\n';
}

/** Generic JSON: {preamp, filters:[{type,freq,gain,q}]} (EQ by Ear-like / devicePEQ-like). */
export function parseJsonEq(text) {
  const j = JSON.parse(text);
  const list = j.filters || j.bands || j.eq || j.peq || (Array.isArray(j) ? j : null);
  if (!list) throw new Error('JSON tidak berisi "filters".');
  const map = { PK: 'PK', PEAK: 'PK', PEAKING: 'PK', LSQ: 'LS', LS: 'LS', LOWSHELF: 'LS', LOW_SHELF: 'LS', HSQ: 'HS', HS: 'HS', HIGHSHELF: 'HS', HIGH_SHELF: 'HS', LP: 'LP', LOWPASS: 'LP', HP: 'HP', HIGHPASS: 'HP' };
  const bands = list.map(f => ({
    type: map[String(f.type || f.filterType || 'PK').toUpperCase().replace(/\s/g, '')] || 'PK',
    freq: +(f.freq ?? f.frequency ?? f.fc), gain: +(f.gain ?? f.gainDb ?? 0), q: +(f.q ?? f.Q ?? 0.707),
    enabled: !(f.disabled || f.enabled === false),
  })).filter(b => b.freq > 0);
  return { bands, preamp: +(j.preamp ?? j.pregain ?? j.preampDb ?? 0), preampMode: 'manual' };
}

export function parseEqText(text) {
  const t = text.trim();
  if (t.startsWith('{') || t.startsWith('[')) return parseJsonEq(t);
  return parseApo(t);
}

/** Frequency response: "freq, dB" per line (squig.link, REW, AutoEQ CSV). Header lines are skipped. */
export function parseFr(text) {
  const pts = [];
  for (const raw of text.split(/\r?\n/)) {
    const m = raw.trim().match(/^([\d.eE+]+)[\s,;\t]+([-+]?[\d.eE+-]+)/);
    if (!m) continue;
    const f = parseFloat(m[1]), v = parseFloat(m[2]);
    if (f > 0 && Number.isFinite(v)) pts.push([f, v]);
  }
  pts.sort((a, b) => a[0] - b[0]);
  if (pts.length < 10) throw new Error('File respons frekuensi perlu minimal 10 baris "frekuensi, dB".');
  return pts;
}
