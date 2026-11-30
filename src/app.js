import { DEVICES, TYPE_NAMES, qRange, isPass, profileIssues, findDevice } from './devices.js';
import { effectivePreamp, autoPreamp, eqCurve, sampleCurve, normalise } from './dsp.js';
import { Graph, miniCurve } from './graph.js';
import { Link, WebHidTransport, AndroidTransport, hex } from './transport.js';
import { SimTransport } from './sim.js';
import * as WP from './walkplay.js';
import * as FI from './fiio.js';
import { parseEqText, toApo, parseFr } from './codecs.js';
import { autoEq, makeTarget } from './autoeq.js';

const $ = s => document.querySelector(s);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'class') e.className = v;
    else if (k === 'html') e.innerHTML = v;
    else if (v !== undefined && v !== false) e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null) e.append(k.nodeType ? k : document.createTextNode(k));
  return e;
};
const uid = () => Math.random().toString(36).slice(2, 10);
const clamp = (v, a, b) => Math.min(Math.max(v, a), b);
const ICONS = ['🎧', '🌙', '🍃', '⭐', '☀️', '⛰️', '🎵', '🔊', '❤️', '⚡', '🌊', '🔥', '🎸', '🎻', '🥁', '🎤'];
const KEY = 'kurvaeq.v1';

// ---------------------------------------------------------------------------------------------------------
// State
const starter = () => [
  { id: uid(), name: 'BASS BOOST', sub: 'contoh', icon: '🔊', preampMode: 'auto', preamp: 0, bands: [{ type: 'LS', freq: 105, gain: 6, q: 0.7, enabled: true }] },
  { id: uid(), name: 'VOKAL LEMBUT', sub: 'contoh', icon: '🎤', preampMode: 'auto', preamp: 0, bands: [{ type: 'PK', freq: 3000, gain: -3, q: 1.2, enabled: true }, { type: 'PK', freq: 6500, gain: -2, q: 2, enabled: true }] },
  { id: uid(), name: 'TREBLE BOOST', sub: 'contoh', icon: '⚡', preampMode: 'auto', preamp: 0, bands: [{ type: 'HS', freq: 8000, gain: 4, q: 0.7, enabled: true }] },
  { id: uid(), name: 'FLAT', sub: 'tanpa EQ', icon: '🎧', preampMode: 'auto', preamp: 0, bands: [] },
];

let S;
try { S = JSON.parse(localStorage.getItem(KEY)); } catch { S = null; }
if (!S || !Array.isArray(S.profiles)) S = { profiles: starter(), currentId: null, targetDevId: DEVICES[0].id, onDac: null, tune: { tgtKind: 'custom', bass: 6, tilt: -0.6 }, ae: { boost: 6 } };
if (!S.currentId || !S.profiles.find(p => p.id === S.currentId)) S.currentId = S.profiles[0]?.id;
S.tune ||= { tgtKind: 'custom', bass: 6, tilt: -0.6 }; S.ae ||= { boost: 6 };
const hist = {}; // id -> {undo:[], redo:[]}
let selected = 0;
let saveTimer;
const save = () => { clearTimeout(saveTimer); saveTimer = setTimeout(() => { try { localStorage.setItem(KEY, JSON.stringify(S)); } catch {} }, 150); };

const cur = () => S.profiles.find(p => p.id === S.currentId) || S.profiles[0];
const conn = { dev: null, transport: null, link: null, session: null, state: null, busy: false, slot: null };
const targetDev = () => conn.dev || DEVICES.find(d => d.id === S.targetDevId) || DEVICES[0];
const snap = p => JSON.stringify({ b: p.bands, p: p.preamp, m: p.preampMode });
const hashOf = p => { const s = snap(p); let h = 0; for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0; return h; };

let lastKey = null, lastAt = 0;
function mutate(fn, key) {
  const p = cur();
  const h = hist[p.id] ||= { undo: [], redo: [] };
  const now = Date.now();
  if (!(key && key === lastKey && now - lastAt < 900)) { h.undo.push(snap(p)); if (h.undo.length > 100) h.undo.shift(); h.redo = []; }
  lastKey = key; lastAt = now;
  fn(p);
  save(); renderEq();
}
function undo(dir) {
  const p = cur(), h = hist[p.id]; if (!h) return;
  const from = dir < 0 ? h.undo : h.redo, to = dir < 0 ? h.redo : h.undo;
  if (!from.length) return;
  to.push(snap(p));
  const s = JSON.parse(from.pop());
  p.bands = s.b; p.preamp = s.p; p.preampMode = s.m; lastKey = null;
  selected = clamp(selected, 0, Math.max(0, p.bands.length - 1));
  save(); renderEq();
}

// ---------------------------------------------------------------------------------------------------------
// UI helpers
let toastTimer;
function toast(msg, action, ms = 3500) {
  const t = $('#toast'); t.hidden = false; t.innerHTML = '';
  t.append(el('span', {}, msg));
  if (action) t.append(el('button', { onclick: () => { t.hidden = true; action.fn(); } }, action.label));
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { t.hidden = true; }, ms);
}
function modal(title, body, buttons) {
  const m = $('#modal'); m.hidden = false;
  $('#modalTitle').textContent = title;
  const b = $('#modalBody'); b.innerHTML = ''; b.append(...[].concat(body));
  const bt = $('#modalBtns'); bt.innerHTML = '';
  const close = () => { m.hidden = true; };
  for (const x of buttons) bt.append(el('button', { class: 'pill ' + (x.cls || ''), onclick: async () => { if ((await x.fn?.()) !== false) close(); } }, x.label));
  m.onclick = e => { if (e.target === m) close(); };
  return close;
}
function download(name, text, type = 'text/plain') {
  if (window.ContourAndroid && window.ContourAndroid.saveFile) { window.ContourAndroid.saveFile(name, text); return; }
  const a = el('a', { href: URL.createObjectURL(new Blob([text], { type })), download: name });
  document.body.append(a); a.click(); setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 1000);
}
function pickFile(accept) {
  return new Promise(res => {
    const f = $('#fileIn'); f.value = ''; f.accept = accept || '';
    f.onchange = async () => { const file = f.files[0]; if (!file) return res(null); res({ name: file.name, text: await file.text() }); };
    f.click();
  });
}
const fmtF = f => f >= 1000 ? (f / 1000).toFixed(f >= 10000 ? 1 : 2).replace(/\.?0+$/, '') + 'k' : String(Math.round(f));
const fmtG = g => (g > 0 ? '+' : '') + g.toFixed(1);

// ---------------------------------------------------------------------------------------------------------
// Logging
const logLines = [];
function log(dir, id, d) {
  const line = `${new Date().toISOString().slice(11, 23)} ${dir} ${id.toString(16).padStart(2, '0')} ${hex(d).replace(/( 00)+$/, '')}`;
  logLines.push(line); if (logLines.length > 400) logLines.shift();
  if ($('#view-dac').classList.contains('on')) { const pre = $('#log'); pre.textContent = logLines.join('\n'); }
}
const note = msg => { logLines.push(`${new Date().toISOString().slice(11, 23)} -- ${msg}`); if (logLines.length > 400) logLines.shift(); };

// ---------------------------------------------------------------------------------------------------------
// Views
document.querySelectorAll('#tabs button').forEach(b => b.onclick = () => show(b.dataset.view));
function show(v) {
  document.querySelectorAll('#tabs button').forEach(b => b.classList.toggle('on', b.dataset.view === v));
  document.querySelectorAll('.view').forEach(s => s.classList.toggle('on', s.id === 'view-' + v));
  if (v === 'eq') renderEq();
  if (v === 'library') renderLibrary();
  if (v === 'tune') renderTune();
  if (v === 'dac') renderDac();
}
$('#connChip').onclick = () => show('dac');

// ---------------------------------------------------------------------------------------------------------
// EQ view
const graph = new Graph($('#graph'), {
  select: i => { selected = i; renderEq(); },
  drag: (i, f, g) => mutate(p => {
    const d = targetDev(), b = p.bands[i];
    b.freq = Math.round(clamp(f, d.freq[0], d.freq[1]));
    if (!isPass(b.type)) b.gain = Math.round(clamp(g, d.gain[0], d.gain[1]) * 10) / 10;
  }, 'drag' + i),
  q: (i, q) => mutate(p => { const b = p.bands[i]; const [a, z] = qRange(targetDev(), b.type); b.q = Math.round(clamp(q, a, z) * 100) / 100; }, 'q' + i),
  add: (f, g) => addBand(f, g),
  remove: i => removeBand(i),
});

function addBand(f = 1000, g = 0) {
  const d = targetDev(), p = cur();
  if (p.bands.length >= d.bands) return toast(`${d.name} punya maksimal ${d.bands} band.`);
  mutate(p => { p.bands.push({ type: 'PK', freq: Math.round(clamp(f, d.freq[0], d.freq[1])), gain: Math.round(clamp(g, d.gain[0], d.gain[1]) * 10) / 10, q: 1, enabled: true }); });
  selected = p.bands.length - 1; renderEq();
}
function removeBand(i) {
  mutate(p => { p.bands.splice(i, 1); });
  selected = clamp(selected, 0, Math.max(0, cur().bands.length - 1)); renderEq();
  toast(`Band ${i + 1} dihapus`, { label: 'URUNGKAN', fn: () => undo(-1) });
}

function trackRow(label, value, unit, frac, onFrac, onType) {
  const bar = el('div', { class: 'bar' }); bar.style.width = `calc(${(frac * 100).toFixed(2)}% - 12px)`;
  const track = el('div', { class: 'track' }, bar);
  const setFromX = e => { const r = track.getBoundingClientRect(); onFrac(clamp((e.clientX - r.left - 6) / (r.width - 12), 0, 1)); };
  track.addEventListener('pointerdown', e => { track.setPointerCapture(e.pointerId); setFromX(e); track.onpointermove = setFromX; });
  track.addEventListener('pointerup', () => { track.onpointermove = null; });
  const b = el('b', { title: 'Klik untuk mengetik' }, value, el('em', {}, unit));
  b.onclick = () => {
    const inp = el('input', { class: 'edit', value: String(value).replace(/\s/g, '').replace('+', ''), inputmode: 'decimal' });
    b.replaceWith(inp); inp.focus(); inp.select();
    const done = ok => { if (ok) { const v = parseFloat(inp.value.replace(',', '.').replace(/k$/i, 'e3')); if (Number.isFinite(v)) onType(v); } renderEq(); };
    inp.onkeydown = e => { if (e.key === 'Enter') done(true); if (e.key === 'Escape') done(false); };
    inp.onblur = () => done(true);
  };
  return el('div', { class: 'row' }, el('div', { class: 'lbl' }, el('small', {}, label), b), track);
}

function renderEq() {
  const p = cur(), d = targetDev();
  if (!p) return;
  if ($('#profName') !== document.activeElement) $('#profName').textContent = p.name;
  $('#profIcon').textContent = p.icon || '🎧';
  const h = hist[p.id];
  $('#undo').disabled = !h || !h.undo.length; $('#redo').disabled = !h || !h.redo.length;
  selected = clamp(selected, 0, Math.max(0, p.bands.length - 1));
  const pre = effectivePreamp(p, d.shelfForm);
  graph.set({ bands: p.bands, selected: p.bands.length ? selected : -1, shelfForm: d.shelfForm, overlays: tuneOverlays(true) });

  const chips = $('#bandChips'); chips.innerHTML = '';
  p.bands.forEach((b, i) => chips.append(el('button', { class: (i === selected ? 'on ' : '') + (b.enabled === false ? 'off' : ''), onclick: () => { selected = i; renderEq(); } }, String(i + 1))));
  if (p.bands.length < d.bands) chips.append(el('button', { title: 'Tambah band', onclick: () => addBand() }, '+'));

  const ed = $('#bandEditor'); ed.innerHTML = '';
  const b = p.bands[selected];
  if (b) {
    const types = Object.keys(TYPE_NAMES).filter(t => t in d.types || t === b.type);
    const seg = el('div', { class: 'seg' });
    types.forEach(t => seg.append(el('button', { class: t === b.type ? 'on' : '', disabled: !(t in d.types), onclick: () => mutate(p => {
      const x = p.bands[selected]; x.type = t; const [qa, qb] = qRange(d, t); x.q = clamp(x.q, qa, qb);
      if (isPass(t)) x.gain = 0;
    }) }, TYPE_NAMES[t])));
    ed.append(seg);
    const lf = Math.log(d.freq[1] / d.freq[0]);
    ed.append(trackRow('FREQ', Math.round(b.freq).toLocaleString('id-ID'), 'Hz', Math.log(b.freq / d.freq[0]) / lf,
      fr => mutate(p => { p.bands[selected].freq = Math.round(d.freq[0] * Math.exp(fr * lf)); }, 'f'),
      v => mutate(p => { p.bands[selected].freq = Math.round(clamp(v, d.freq[0], d.freq[1])); })));
    if (!isPass(b.type)) ed.append(trackRow('GAIN', fmtG(b.gain), 'dB', (b.gain - d.gain[0]) / (d.gain[1] - d.gain[0]),
      fr => mutate(p => { p.bands[selected].gain = Math.round((d.gain[0] + fr * (d.gain[1] - d.gain[0])) * 10) / 10; }, 'g'),
      v => mutate(p => { p.bands[selected].gain = Math.round(clamp(v, d.gain[0], d.gain[1]) * 10) / 10; })));
    const [qa, qb] = qRange(d, b.type), lq = Math.log(qb / qa);
    ed.append(trackRow('Q', (+b.q).toFixed(2), '', Math.log(b.q / qa) / lq,
      fr => mutate(p => { p.bands[selected].q = Math.round(qa * Math.exp(fr * lq) * 100) / 100; }, 'q'),
      v => mutate(p => { p.bands[selected].q = Math.round(clamp(v, qa, qb) * 1000) / 1000; })));
    ed.append(el('div', { class: 'band-actions' },
      el('button', { class: 'pill ghost', onclick: () => mutate(p => { const x = p.bands[selected]; x.enabled = x.enabled === false; }) }, b.enabled === false ? 'AKTIFKAN' : 'NONAKTIFKAN'),
      el('button', { class: 'pill ghost', onclick: () => removeBand(selected) }, 'HAPUS BAND')));
  } else {
    ed.append(el('div', { class: 'muted' }, 'Belum ada band. Klik-ganda di grafik atau tekan + untuk menambah.'));
  }

  $('#preVal').innerHTML = `${fmtG(pre)}<em>dB</em>`;
  document.querySelectorAll('#preMode button').forEach(x => x.classList.toggle('on', x.dataset.m === (p.preampMode || 'auto')));
  $('#preSliderRow').hidden = p.preampMode !== 'manual';
  const ps = $('#preSlider'); ps.min = Math.max(d.preamp.min, -30); ps.max = Math.max(d.preamp.max, 0); ps.value = p.preamp;

  // slot picker (FiiO)
  const sp = $('#slotPicker'); sp.innerHTML = '';
  if (conn.dev && conn.dev.family === 'fiio' && conn.dev.slots.user.length > 1) {
    const names = conn.state?.names || {};
    conn.dev.slots.user.forEach(s => sp.append(el('button', { class: (s === conn.slot ? 'on ' : '') + (s === conn.state?.slot ? 'active' : ''), onclick: () => { conn.slot = s; renderEq(); } },
      el('small', {}, conn.dev.slots.labels[s] || 'USER'), el('b', {}, names[s] || conn.dev.slots.labels[s]))));
  }

  // issues
  const iss = profileIssues(d, p);
  const box = $('#issues'); box.className = 'issues';
  if (iss.length) box.innerHTML = iss.map(x => '• ' + x).join('<br>');
  else if (conn.dev && d.note) { box.className = 'issues warn'; box.textContent = d.note; }
  else box.innerHTML = '';

  const send = $('#sendBtn');
  if (!conn.busy) {
    const on = S.onDac && conn.dev && S.onDac.devId === conn.dev.id && S.onDac.profileId === p.id && S.onDac.hash === hashOf(p) && (conn.dev.family !== 'fiio' || S.onDac.slot === conn.slot);
    send.classList.toggle('ondac', !!on);
    send.querySelector('.txt').textContent = !conn.dev ? 'HUBUNGKAN DAC UNTUK MENGIRIM' : on ? '✓ ADA DI DAC' : 'TAHAN UNTUK KIRIM';
  }
}

$('#profName').addEventListener('input', () => { cur().name = $('#profName').textContent.trim().slice(0, 40) || 'TANPA NAMA'; save(); });
$('#profName').addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); e.target.blur(); } });
$('#profIcon').onclick = () => {
  const grid = el('div', { class: 'icons' });
  let close;
  ICONS.forEach(ic => grid.append(el('button', { onclick: () => { cur().icon = ic; save(); renderEq(); close(); } }, ic)));
  const sub = el('input', { type: 'text', value: cur().sub || '', placeholder: 'Keterangan (mis. nama IEM)' });
  close = modal('Ikon & keterangan', [grid, sub], [{ label: 'Simpan', cls: 'accent', fn: () => { cur().sub = sub.value; save(); } }]);
};
$('#undo').onclick = () => undo(-1);
$('#redo').onclick = () => undo(1);
$('#clearEq').onclick = () => { mutate(p => { p.bands = []; }); toast('EQ dikosongkan', { label: 'URUNGKAN', fn: () => undo(-1) }); };
document.querySelectorAll('#preMode button').forEach(b => b.onclick = () => mutate(p => {
  if (b.dataset.m === 'manual' && p.preampMode !== 'manual') p.preamp = Math.floor(autoPreamp(p.bands, targetDev().shelfForm) * 2) / 2;
  p.preampMode = b.dataset.m;
}));
$('#preSlider').oninput = e => mutate(p => { p.preamp = +e.target.value; }, 'pre');
document.addEventListener('keydown', e => {
  if (e.target.closest('input,textarea,[contenteditable]')) return;
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') { e.preventDefault(); undo(e.shiftKey ? 1 : -1); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') { e.preventDefault(); undo(1); }
  if (e.key === 'Delete' && $('#view-eq').classList.contains('on') && cur().bands[selected]) removeBand(selected);
});

// HOLD TO SEND
{
  const btn = $('#sendBtn'); let t;
  const cancel = () => { clearTimeout(t); btn.classList.remove('holding'); };
  btn.addEventListener('pointerdown', e => {
    if (conn.busy) return;
    if (!conn.dev) { show('dac'); return; }
    btn.setPointerCapture(e.pointerId); btn.classList.add('holding');
    t = setTimeout(() => { btn.classList.remove('holding'); sendNow(); }, 700);
  });
  btn.addEventListener('pointerup', cancel); btn.addEventListener('pointercancel', cancel); btn.addEventListener('pointerleave', cancel);
}

async function sendNow() {
  const p = cur(), d = conn.dev;
  const iss = profileIssues(d, p);
  if (iss.length) return toast('Profil belum cocok dengan DAC: ' + iss[0]);
  const btn = $('#sendBtn'), fill = btn.querySelector('.fill'), txt = btn.querySelector('.txt');
  conn.busy = true; btn.classList.add('busy'); setChip();
  const prog = (a, b, what) => { fill.style.width = (a / b * 100) + '%'; txt.textContent = `MENGIRIM… ${what || ''}`.toUpperCase(); };
  prog(0, 1, '');
  try {
    let r;
    if (d.family === 'walkplay') r = await conn.session.write(p, prog);
    else r = await conn.session.write(p, conn.slot, prog);
    conn.state = r.state || conn.state;
    if (r.ok) {
      S.onDac = { devId: d.id, profileId: p.id, hash: hashOf(p), slot: conn.slot };
      if (d.family === 'fiio' && d.slots.names !== 'none' && !r.pending) {
        try { const nm = await conn.session.rename(conn.slot, p.name); conn.state.names = { ...(conn.state.names || {}), [conn.slot]: nm }; } catch (e) { note('rename: ' + e.message); }
      }
      save();
      toast(r.pending ? r.warnings[r.warnings.length - 1] : '✓ Terkirim, dibaca ulang & cocok. Aman untuk dicabut.' + (r.warnings.length ? ' ' + r.warnings[0] : ''), null, 5000);
    } else toast('Verifikasi gagal: ' + r.problems.join(', ') + '. Coba kirim lagi.', null, 6000);
  } catch (e) {
    note('send error: ' + e.message);
    toast('Gagal mengirim: ' + e.message, null, 6000);
  } finally {
    conn.busy = false; btn.classList.remove('busy'); fill.style.width = ''; setChip(); renderEq();
  }
}

// ---------------------------------------------------------------------------------------------------------
// Library
function renderLibrary() {
  const list = $('#libList'), arch = $('#archList'); list.innerHTML = ''; arch.innerHTML = '';
  for (const p of S.profiles) {
    const c = el('canvas');
    const on = S.onDac && conn.dev && S.onDac.profileId === p.id && S.onDac.devId === conn.dev.id && S.onDac.hash === hashOf(p);
    const card = el('div', { class: 'card-p' + (p.id === S.currentId ? ' cur' : ''), onclick: e => { if (e.target.closest('.acts')) return; S.currentId = p.id; selected = 0; save(); show('eq'); } },
      el('div', { class: 'ic' }, p.icon || '🎧'),
      el('div', { class: 'nm' }, el('b', {}, p.name), el('small', {}, p.sub || `${p.bands.length} band`)),
      c, on ? el('span', { class: 'tag' }, 'DI DAC') : null,
      el('div', { class: 'acts' },
        el('button', { title: 'Duplikat', onclick: () => { const n = { ...structuredClone(p), id: uid(), name: p.name + ' 2' }; S.profiles.splice(S.profiles.indexOf(p) + 1, 0, n); save(); renderLibrary(); } }, '⧉'),
        el('button', { title: 'Ekspor teks APO', onclick: () => download(p.name.replace(/\W+/g, '_') + '.txt', toApo(p, effectivePreamp(p, targetDev().shelfForm))) }, '⇩'),
        el('button', { title: p.archived ? 'Kembalikan' : 'Arsipkan', onclick: () => { p.archived = !p.archived; save(); renderLibrary(); } }, p.archived ? '↺' : '🗄'),
        el('button', { title: 'Hapus', onclick: () => delProfile(p) }, '🗑')));
    (p.archived ? arch : list).append(card);
    requestAnimationFrame(() => miniCurve(c, p.bands, targetDev().shelfForm));
  }
}
function delProfile(p) {
  if (S.profiles.filter(x => !x.archived).length <= 1 && !p.archived) return toast('Minimal satu profil.');
  const i = S.profiles.indexOf(p); S.profiles.splice(i, 1);
  if (S.currentId === p.id) S.currentId = S.profiles.find(x => !x.archived)?.id;
  save(); renderLibrary();
  toast(`${p.name} dihapus`, { label: 'URUNGKAN', fn: () => { S.profiles.splice(i, 0, p); save(); renderLibrary(); } }, 6000);
}
function addProfile(p) {
  const n = { id: uid(), icon: '🎧', sub: '', preampMode: 'auto', preamp: 0, bands: [], ...p };
  S.profiles.unshift(n); S.currentId = n.id; selected = 0; save(); return n;
}
$('#newProfile').onclick = () => { addProfile({ name: 'PROFIL BARU' }); show('eq'); $('#profName').focus(); };
$('#importBtn').onclick = () => {
  const ta = el('textarea', { placeholder: 'Tempel teks Equalizer APO / AutoEQ (Preamp: … / Filter 1: ON PK Fc … Hz Gain … dB Q …) atau JSON' });
  const name = el('input', { type: 'text', placeholder: 'Nama profil' });
  modal('Impor EQ', [name, ta, el('button', { class: 'pill ghost', onclick: async () => { const f = await pickFile('.txt,.json,.csv'); if (f) { ta.value = f.text; name.value ||= f.name.replace(/\.[^.]+$/, ''); } } }, 'Pilih file…')],
    [{ label: 'Batal' }, { label: 'Impor', cls: 'accent', fn: () => {
      try {
        const r = parseEqText(ta.value);
        const p = addProfile({ name: (name.value || 'IMPOR').toUpperCase(), sub: r.channels > 1 ? 'kanal pertama' : 'impor', bands: r.bands, preamp: r.preamp, preampMode: 'auto' });
        const iss = profileIssues(targetDev(), p);
        toast(`Diimpor ${r.bands.length} band` + (iss.length ? ` — perhatian: ${iss[0]}` : ''), null, 5000);
        show('eq');
      } catch (e) { toast(e.message); return false; }
    } }]);
};
$('#libMenuBtn').onclick = () => modal('Pustaka', [el('div', { class: 'muted' }, 'Cadangkan atau pulihkan seluruh pustaka (JSON).')], [
  { label: 'Ekspor semua', fn: () => download('kurvaeq-library.json', JSON.stringify({ app: 'KurvaEQ', version: 1, profiles: S.profiles }, null, 1), 'application/json') },
  { label: 'Pulihkan…', fn: async () => {
    const f = await pickFile('.json'); if (!f) return;
    try { const j = JSON.parse(f.text); const ps = (j.profiles || []).map(p => ({ ...p, id: uid() })); S.profiles.push(...ps); save(); renderLibrary(); toast(`${ps.length} profil ditambahkan`); }
    catch (e) { toast('File tidak valid: ' + e.message); }
  } },
  { label: 'Salin APO profil aktif', fn: () => { const p = cur(); navigator.clipboard?.writeText(toApo(p, effectivePreamp(p, targetDev().shelfForm))).then(() => toast('Disalin')); } },
]);

// ---------------------------------------------------------------------------------------------------------
// Tune (measurement / target / AutoEQ)
function targetPts() {
  const t = S.tune;
  if (t.tgtKind === 'flat') return makeTarget('flat', 0, 0);
  if (t.tgtKind === 'file' && t.tgt) return t.tgt;
  return makeTarget('custom', t.bass, t.tilt);
}
function tuneOverlays(small) {
  const t = S.tune; if (!t.meas) return [];
  const m = normalise(t.meas), tg = normalise(targetPts());
  const p = cur(), d = targetDev();
  const grid = [...Array(200)].map((_, i) => 20 * Math.pow(1000, i / 199));
  const eq = eqCurve(p.bands, grid, d.shelfForm);
  const res = f => { let i = Math.round(Math.log(f / 20) / Math.log(1000) * 199); i = clamp(i, 0, 199); return sampleCurve(m, f) + eq[i]; };
  const o = [
    { fn: f => sampleCurve(m, f), color: '#8e8781', width: 1.5 },
    { fn: f => sampleCurve(tg, f), color: '#6fb6ff', width: 1.5, dash: [6, 4] },
    { fn: res, color: '#ef7a3a', width: 2.2 },
  ];
  return small ? o.map(x => ({ ...x, width: (x.width || 1.5) * 0.7, color: x.color + '99' })) : o;
}
const tuneGraph = new Graph($('#tuneGraph'), {
  select: i => { selected = i; renderTune(); },
  drag: (i, f, g) => { mutate(p => { const d = targetDev(), b = p.bands[i]; b.freq = Math.round(clamp(f, d.freq[0], d.freq[1])); if (!isPass(b.type)) b.gain = Math.round(clamp(g, d.gain[0], d.gain[1]) * 10) / 10; }, 'drag' + i); renderTune(); },
  q: (i, q) => { mutate(p => { const b = p.bands[i]; const [a, z] = qRange(targetDev(), b.type); b.q = Math.round(clamp(q, a, z) * 100) / 100; }, 'q' + i); renderTune(); },
  add: (f, g) => { addBand(f, g); renderTune(); },
  remove: i => { removeBand(i); renderTune(); },
});
function renderTune() {
  const t = S.tune, d = targetDev(), p = cur();
  tuneGraph.set({ bands: p.bands, selected, shelfForm: d.shelfForm, overlays: tuneOverlays(false) });
  $('#measInfo').textContent = t.meas ? `${t.measName || 'pengukuran'} — ${t.meas.length} titik` : 'Belum ada. Tanpa pengukuran, grafik ini hanya menampilkan kurva EQ.';
  document.querySelectorAll('#tgtKind button').forEach(b => b.classList.toggle('on', b.dataset.k === t.tgtKind));
  $('#tgtBass').value = t.bass; $('#tgtTilt').value = t.tilt; $('#bassVal').textContent = t.bass; $('#tiltVal').textContent = t.tilt;
  $('#tgtBass').disabled = $('#tgtTilt').disabled = t.tgtKind !== 'custom';
  $('#tgtInfo').textContent = t.tgtKind === 'file' ? (t.tgt ? t.tgtName : 'Muat file target dulu.') : t.tgtKind === 'flat' ? 'Target datar (0 dB).' : 'Bass shelf di 105 Hz + kemiringan per oktaf (titik 1 kHz).';
  const ab = $('#aeBands'); ab.max = d.bands; if (!S.ae.bands || S.ae.bands > d.bands) S.ae.bands = d.bands; ab.value = S.ae.bands; $('#aeBandsVal').textContent = S.ae.bands;
  const bo = $('#aeBoost'); bo.max = d.gain[1]; bo.value = Math.min(S.ae.boost, d.gain[1]); $('#aeBoostVal').textContent = bo.value;
  $('#aeShelves').checked = S.ae.shelves !== false;
}
async function loadMeas(text, name) {
  try { S.tune.meas = parseFr(text); S.tune.measName = name; save(); renderTune(); toast('Pengukuran dimuat'); } catch (e) { toast(e.message); }
}
$('#loadMeas').onclick = async () => { const f = await pickFile('.csv,.txt'); if (f) loadMeas(f.text, f.name); };
$('#pasteMeas').onclick = () => { const ta = el('textarea', { placeholder: '20, 95.1\n21, 95.3\n…' }); modal('Tempel respons frekuensi', [ta], [{ label: 'Batal' }, { label: 'Muat', cls: 'accent', fn: () => loadMeas(ta.value, 'tempelan') }]); };
$('#clearMeas').onclick = () => { S.tune.meas = null; save(); renderTune(); };
document.querySelectorAll('#tgtKind button').forEach(b => b.onclick = () => { S.tune.tgtKind = b.dataset.k; save(); renderTune(); });
$('#tgtBass').oninput = e => { S.tune.bass = +e.target.value; save(); renderTune(); };
$('#tgtTilt').oninput = e => { S.tune.tilt = +e.target.value; save(); renderTune(); };
$('#loadTgt').onclick = async () => { const f = await pickFile('.csv,.txt'); if (!f) return; try { S.tune.tgt = parseFr(f.text); S.tune.tgtName = f.name; S.tune.tgtKind = 'file'; save(); renderTune(); } catch (e) { toast(e.message); } };
$('#aeBands').oninput = e => { S.ae.bands = +e.target.value; save(); renderTune(); };
$('#aeBoost').oninput = e => { S.ae.boost = +e.target.value; save(); renderTune(); };
$('#aeShelves').onchange = e => { S.ae.shelves = e.target.checked; save(); };
$('#runAe').onclick = () => {
  if (!S.tune.meas) return toast('Muat pengukuran dulu.');
  const d = targetDev();
  const r = autoEq(d, S.tune.meas, targetPts(), { bands: S.ae.bands, maxBoost: S.ae.boost, shelves: S.ae.shelves !== false });
  const name = (S.tune.measName || 'AUTOEQ').replace(/\.[^.]+$/, '').toUpperCase().slice(0, 24);
  addProfile({ name, sub: 'AutoEQ · ' + d.name, bands: r.bands, preampMode: 'auto' });
  $('#aeInfo').textContent = `${r.bands.length} band, sisa error ±${r.rms.toFixed(2)} dB (RMS). Profil baru dibuat.`;
  renderTune();
};

// ---------------------------------------------------------------------------------------------------------
// DAC view
const devSel = $('#targetDev');
DEVICES.forEach(d => devSel.append(el('option', { value: d.id }, d.name + (d.experimental ? ' (eksperimental)' : ''))));
devSel.onchange = () => { S.targetDevId = devSel.value; save(); renderDac(); };
$('#devTable').append(el('table', { class: 'dev' },
  el('tr', {}, el('th', {}, 'DAC'), el('th', {}, 'Band'), el('th', {}, 'Filter'), el('th', {}, 'Gain'), el('th', {}, 'Preamp'), el('th', {}, 'USB')),
  DEVICES.map(d => el('tr', {}, el('td', {}, d.name), el('td', {}, String(d.bands)), el('td', {}, Object.keys(d.types).join(' ')),
    el('td', {}, `${d.gain[0]}…+${d.gain[1]}`), el('td', {}, d.preamp.writable ? `${d.preamp.min}…${d.preamp.max}` : 'tetap'),
    el('td', {}, `${d.vid.toString(16).padStart(4, '0')}:${d.pid.toString(16).padStart(4, '0')}`)))));

function setChip() {
  const c = $('#connChip');
  c.classList.toggle('on', !!conn.dev && !conn.busy); c.classList.toggle('busy', conn.busy);
  c.querySelector('span').textContent = conn.busy ? 'SIBUK…' : conn.dev ? conn.dev.name.toUpperCase() : 'TIDAK ADA DAC';
}
function renderDac() {
  devSel.value = targetDev().id; devSel.disabled = !!conn.dev;
  const d = targetDev();
  $('#targetInfo').textContent = `${d.bands} band · ${Object.keys(d.types).map(t => TYPE_NAMES[t]).join(', ')} · gain ${d.gain[0]}…+${d.gain[1]} dB · preamp ${d.preamp.writable ? d.preamp.min + '…' + d.preamp.max + ' dB' + (d.preamp.whole ? ' (dB bulat)' : '') : 'tidak ditulis'}` + (d.note ? ' · ' + d.note : '');
  const st = $('#dacStatus'); st.innerHTML = '';
  if (!conn.dev) {
    const env = AndroidTransport.available() ? 'Android (USB host)' : WebHidTransport.available() ? 'WebHID tersedia' : 'WebHID TIDAK tersedia di browser ini';
    st.append(el('div', { class: 'big' }, 'Tidak terhubung'), el('div', { class: 'muted' }, `Colok DAC lalu tekan HUBUNGKAN DAC. Lingkungan: ${env}.` + (!AndroidTransport.available() && !WebHidTransport.available() ? ' Gunakan Chrome/Edge di PC, aplikasi Windows, atau aplikasi Android.' : '')));
  } else {
    const s = conn.state || {};
    const kv = el('div', { class: 'kv' });
    const add = (k, v) => kv.append(el('span', {}, k), el('span', {}, v));
    add('Jalur', conn.transport.info.kind);
    add('USB', `${conn.transport.info.vid.toString(16).padStart(4, '0')}:${conn.transport.info.pid.toString(16).padStart(4, '0')} ${conn.transport.info.productName || ''}`);
    if (s.version) add('Firmware', s.version);
    if (s.family === 'walkplay') add('Preamp DAC', `${s.preamp} dB`);
    if (s.family === 'fiio') { add('Slot aktif', conn.dev.slots.labels[s.slot] || String(s.slot)); add('Preamp DAC', `${((s.preamp10 - conn.dev.preamp.offset * 10) / 10).toFixed(1)} dB`); }
    st.append(el('div', { class: 'big on' }, '● ' + conn.dev.name), kv);
  }
  $('#connectBtn').hidden = !!conn.dev; $('#disconnectBtn').hidden = !conn.dev; $('#readBtn').disabled = !conn.dev;
  $('#demoBtn').hidden = !!conn.dev;
  const sc = $('#slotCard'), sl = $('#slotList'); sl.innerHTML = '';
  sc.hidden = !(conn.dev && conn.dev.family === 'fiio');
  if (!sc.hidden) {
    for (const s of conn.dev.slots.user) {
      const nm = conn.state?.names?.[s];
      sl.append(el('div', { class: 'slotline' }, el('span', { class: 'muted' }, conn.dev.slots.labels[s]), el('b', {}, nm || '—'),
        s === conn.state?.slot ? el('span', { class: 'muted' }, 'aktif') : null,
        conn.dev.slots.names !== 'none' ? el('button', { class: 'pill ghost', onclick: () => renameSlot(s) }, 'Ganti nama') : null,
        el('button', { class: 'pill ghost', onclick: () => { conn.slot = s; show('eq'); } }, 'Kirim ke sini')));
    }
  }
  $('#log').textContent = logLines.join('\n');
  setChip();
}
async function renameSlot(s) {
  const inp = el('input', { type: 'text', value: conn.state?.names?.[s] || '', maxlength: conn.dev.slots.nameLength });
  modal('Nama slot (A–Z, 0–9)', [inp], [{ label: 'Batal' }, { label: 'Simpan ke DAC', cls: 'accent', fn: async () => {
    try { const n = await conn.session.rename(s, inp.value); conn.state.names = { ...(conn.state.names || {}), [s]: n }; renderDac(); toast('Nama tersimpan'); } catch (e) { toast(e.message); }
  } }]);
}

async function attach(transport, dev) {
  if (!dev) { toast('DAC ini belum didukung.'); return; }
  const link = new Link(transport, log);
  conn.dev = dev; conn.transport = transport; conn.link = link;
  conn.session = dev.family === 'walkplay' ? new WP.WalkPlaySession(dev, link) : new FI.FiioSession(dev, link);
  transport.onDetach = () => detach('DAC dicabut');
  S.targetDevId = dev.id; save();
  note(`connected ${dev.name} via ${transport.info.kind}`);
  await readDac(false);
  setChip(); renderDac(); renderEq();
}
async function detach(msg) {
  try { await conn.transport?.close(); } catch {}
  Object.assign(conn, { dev: null, transport: null, link: null, session: null, state: null, busy: false });
  setChip(); renderDac(); renderEq();
  if (msg) toast(msg);
}
async function readDac(asProfile) {
  if (!conn.session) return;
  conn.busy = true; setChip();
  try {
    const st = await conn.session.read();
    conn.state = st;
    if (conn.dev.family === 'fiio') conn.slot = conn.dev.slots.user.includes(st.slot) ? st.slot : (conn.slot ?? conn.dev.slots.user[0]);
    if (asProfile) {
      const conv = conn.dev.family === 'walkplay' ? WP.toProfile(conn.dev, st) : FI.toProfile(conn.dev, st);
      const label = conn.dev.family === 'fiio' ? (st.names?.[st.slot] || conn.dev.slots.labels[st.slot] || 'DAC') : 'DAC';
      const p = addProfile({ name: ('DARI ' + label).toUpperCase(), sub: conn.dev.name, bands: conv.bands, preamp: conv.preamp, preampMode: 'manual' });
      S.onDac = { devId: conn.dev.id, profileId: p.id, hash: hashOf(p), slot: conn.slot }; save();
      toast(`EQ dibaca dari DAC: ${conv.bands.length} band`);
      show('eq');
    }
  } catch (e) { note('read error: ' + e.message); toast('Gagal membaca DAC: ' + e.message, null, 6000); }
  finally { conn.busy = false; setChip(); renderDac(); }
}

$('#connectBtn').onclick = async () => {
  try {
    if (AndroidTransport.available()) {
      const list = AndroidTransport.list();
      if (!list.length) return toast('Tidak ada DAC yang didukung terdeteksi lewat USB OTG.');
      const pick = async item => { try { const r = await AndroidTransport.connect(item.id); await attach(r.transport, r.dev); } catch (e) { toast(e.message); } };
      if (list.length === 1) return pick(list[0]);
      return modal('Pilih DAC', list.map(x => el('button', { class: 'pill', onclick: () => { pick(x); $('#modal').hidden = true; } }, x.productName || findDevice(x.vid, x.pid)?.name)), [{ label: 'Batal' }]);
    }
    if (!WebHidTransport.available()) return toast('Browser ini tidak mendukung WebHID. Pakai Chrome/Edge desktop, aplikasi Windows atau Android.', null, 6000);
    const r = await WebHidTransport.request();
    if (!r) return toast('Tidak ada DAC yang dipilih.');
    await attach(r.transport, r.dev);
  } catch (e) { if (e.name !== 'NotFoundError') toast('Gagal terhubung: ' + e.message); }
};
$('#disconnectBtn').onclick = () => detach();
$('#readBtn').onclick = () => readDac(true);
$('#demoBtn').onclick = () => { const d = targetDev(); attach(new SimTransport(d), d); };
$('#copyLog').onclick = () => navigator.clipboard?.writeText(logLines.join('\n')).then(() => toast('Log disalin'));

if (WebHidTransport.available()) {
  navigator.hid.addEventListener('disconnect', e => { if (conn.transport && conn.transport.h === e.device) detach('DAC dicabut'); });
  navigator.hid.addEventListener('connect', async () => { if (!conn.dev) { const r = await WebHidTransport.granted().catch(() => null); if (r) attach(r.transport, r.dev); } });
  WebHidTransport.granted().then(r => { if (r) attach(r.transport, r.dev); }).catch(() => {});
}
window.__contourAttached = () => { if (!conn.dev && AndroidTransport.available()) $('#connectBtn').click(); };

// boot
save(); renderEq(); setChip();
window.addEventListener('resize', () => { graph.draw(); tuneGraph.draw(); });
