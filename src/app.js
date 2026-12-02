import { DEVICES, TYPE_NAMES, qRange, isPass, profileIssues, findDevice } from './devices.js';
import { effectivePreamp, autoPreamp, eqCurve, sampleCurve, normalise } from './dsp.js';
import { Graph, miniCurve, cssColor } from './graph.js';
import { Link, WebHidTransport, AndroidTransport, hex } from './transport.js';
import { SimTransport } from './sim.js';
import * as WP from './walkplay.js';
import * as FI from './fiio.js';
import { parseEqText, toApo, parseFr } from './codecs.js';
import { autoEq, makeTarget } from './autoeq.js';

// ---------------------------------------------------------------------------------------------------------
// Helpers
const $ = s => document.querySelector(s);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'class') e.className = v;
    else if (k === 'html') e.innerHTML = v;
    else if (v !== undefined && v !== false && v !== null) e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null && k !== false) e.append(k.nodeType ? k : document.createTextNode(k));
  return e;
};
const icon = (id, cls) => {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  if (cls) s.setAttribute('class', cls);
  const u = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  u.setAttribute('href', '#' + id); s.append(u); return s;
};
const uid = () => Math.random().toString(36).slice(2, 10);
const clamp = (v, a, b) => Math.min(Math.max(v, a), b);
const r1 = v => Math.round(v * 10) / 10;
const fmtG = g => (g > 0 ? '+' : g < 0 ? '−' : '') + Math.abs(g).toFixed(1);
const hz = f => f >= 1000 ? `${+(f / 1000).toFixed(f >= 10000 ? 1 : 2)} kHz` : `${Math.round(f)} Hz`;

const PROFILE_ICONS = ['headphones', 'music', 'mic', 'speaker', 'bolt', 'moon', 'star'];
const EMOJI_ICON = { '🎧': 'headphones', '🔊': 'speaker', '🎤': 'mic', '⚡': 'bolt', '🌙': 'moon', '⭐': 'star', '🎵': 'music', '🎸': 'music', '🎻': 'music', '🥁': 'music' };
const iconOf = p => PROFILE_ICONS.includes(p.icon) ? p.icon : (EMOJI_ICON[p.icon] || 'headphones');

// ---------------------------------------------------------------------------------------------------------
// State (same storage format as before: existing libraries keep working)
const KEY = 'kurvaeq.v1';
const starter = () => [
  { id: uid(), name: 'Bass boost', sub: 'Starter', icon: 'speaker', preampMode: 'auto', preamp: 0, bands: [{ type: 'LS', freq: 105, gain: 6, q: 0.7, enabled: true }] },
  { id: uid(), name: 'Softer vocals', sub: 'Starter', icon: 'mic', preampMode: 'auto', preamp: 0, bands: [{ type: 'PK', freq: 3000, gain: -3, q: 1.2, enabled: true }, { type: 'PK', freq: 6500, gain: -2, q: 2, enabled: true }] },
  { id: uid(), name: 'Treble boost', sub: 'Starter', icon: 'bolt', preampMode: 'auto', preamp: 0, bands: [{ type: 'HS', freq: 8000, gain: 4, q: 0.7, enabled: true }] },
  { id: uid(), name: 'Flat', sub: 'No EQ', icon: 'headphones', preampMode: 'auto', preamp: 0, bands: [] },
];
const QUICK_STARTS = { 'Bass boost': [{ type: 'LS', freq: 105, gain: 6, q: 0.7 }], 'Softer vocals': [{ type: 'PK', freq: 3000, gain: -3, q: 1.2 }, { type: 'PK', freq: 6500, gain: -2, q: 2 }], 'Treble boost': [{ type: 'HS', freq: 8000, gain: 4, q: 0.7 }] };

let S;
try { S = JSON.parse(localStorage.getItem(KEY)); } catch { S = null; }
if (!S || !Array.isArray(S.profiles)) S = { profiles: starter(), currentId: null, targetDevId: DEVICES[0].id, onDac: null, tune: {}, ae: {} };
S.tune = { tgtKind: 'custom', bass: 6, tilt: -0.6, ...(S.tune || {}) };
S.ae = { boost: 6, shelves: true, ...(S.ae || {}) };
if (!S.profiles.some(p => !p.archived)) S.profiles.unshift(starter()[3]);
if (!S.currentId || !S.profiles.find(p => p.id === S.currentId && !p.archived)) S.currentId = S.profiles.find(p => !p.archived).id;

const hist = {};
let selected = 0;
let saveTimer;
const save = () => { clearTimeout(saveTimer); saveTimer = setTimeout(() => { try { localStorage.setItem(KEY, JSON.stringify(S)); } catch {} }, 150); };
const cur = () => S.profiles.find(p => p.id === S.currentId) || S.profiles[0];
const conn = { dev: null, transport: null, link: null, session: null, state: null, busy: false, slot: null };
const targetDev = () => conn.dev || DEVICES.find(d => d.id === S.targetDevId) || DEVICES[0];
const snap = p => JSON.stringify({ b: p.bands, p: p.preamp, m: p.preampMode });
const hashOf = p => { const s = snap(p); let h = 0; for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0; return h; };
const isOnDac = p => !!(S.onDac && conn.dev && S.onDac.devId === conn.dev.id && S.onDac.profileId === p.id && S.onDac.hash === hashOf(p) && (conn.dev.family !== 'fiio' || S.onDac.slot === conn.slot));
const slotLabel = s => conn.dev?.slots?.labels?.[s] || `Slot ${s}`;
const slotName = s => conn.state?.names?.[s] || slotLabel(s);

let lastKey = null, lastAt = 0;
function mutate(fn, key) {
  const p = cur();
  const h = hist[p.id] ||= { undo: [], redo: [] };
  const now = Date.now();
  if (!(key && key === lastKey && now - lastAt < 900)) { h.undo.push(snap(p)); if (h.undo.length > 100) h.undo.shift(); h.redo = []; }
  lastKey = key; lastAt = now;
  fn(p);
  save(); renderEditor(); renderLibrary();
}
function undo(dir) {
  const p = cur(), h = hist[p.id]; if (!h) return;
  const from = dir < 0 ? h.undo : h.redo, to = dir < 0 ? h.redo : h.undo;
  if (!from.length) return;
  to.push(snap(p));
  const s = JSON.parse(from.pop());
  p.bands = s.b; p.preamp = s.p; p.preampMode = s.m; lastKey = null;
  selected = clamp(selected, 0, Math.max(0, p.bands.length - 1));
  save(); renderEditor(); renderLibrary();
}

// ---------------------------------------------------------------------------------------------------------
// Toast, sheets, menus, files
let toastTimer;
function toast(msg, action, ms = 4000) {
  const t = $('#toast'); t.hidden = false; t.replaceChildren(el('span', {}, msg));
  if (action) t.append(el('button', { onclick: () => { t.hidden = true; action.fn(); } }, action.label));
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { t.hidden = true; }, ms);
}
document.querySelectorAll('dialog').forEach(d => {
  d.addEventListener('click', e => { if (e.target === d || e.target.closest('[data-close]')) d.close(); });
});
function textSheet(title, body, actions = []) {
  const d = $('#textSheet');
  $('#textTitle').textContent = title;
  const foot = el('div', { class: 'sheet-actions' }, actions.map(a => el('button', {
    class: 'btn ' + (a.primary ? 'primary' : ''), onclick: async () => { if ((await a.fn?.()) !== false) d.close(); },
  }, a.label)));
  $('#textBody').replaceChildren(...[].concat(body), actions.length ? foot : '');
  d.showModal();
  return d;
}
function menu(btn, box) {
  const close = () => { box.hidden = true; btn.setAttribute('aria-expanded', 'false'); };
  btn.addEventListener('click', e => {
    e.stopPropagation();
    const open = box.hidden;
    document.querySelectorAll('.menu').forEach(m => { m.hidden = true; });
    box.hidden = !open; btn.setAttribute('aria-expanded', String(open));
    if (open) box.querySelector('button')?.focus();
  });
  box.addEventListener('click', e => { if (e.target.closest('button')) close(); });
  box.addEventListener('keydown', e => {
    const items = [...box.querySelectorAll('button')], i = items.indexOf(document.activeElement);
    if (e.key === 'Escape') { close(); btn.focus(); }
    if (e.key === 'ArrowDown') { e.preventDefault(); items[(i + 1) % items.length].focus(); }
    if (e.key === 'ArrowUp') { e.preventDefault(); items[(i - 1 + items.length) % items.length].focus(); }
  });
  document.addEventListener('click', e => { if (!box.hidden && !box.contains(e.target)) close(); });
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

// ---------------------------------------------------------------------------------------------------------
// Theme: system (default), light, dark
const themeIcon = { system: 'i-monitor', light: 'i-sun', dark: 'i-moon' };
function currentTheme() { try { return localStorage.getItem('kurvaeq.theme') || 'system'; } catch { return 'system'; } }
function applyTheme(t) {
  if (t === 'system') delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = t;
  try { localStorage.setItem('kurvaeq.theme', t); } catch {}
  document.querySelectorAll('#themeMenu button').forEach(b => b.setAttribute('aria-checked', String(b.dataset.theme === t)));
  $('#themeIcon').setAttribute('href', '#' + themeIcon[t]);
  $('#themeBtn').setAttribute('aria-label', `Theme: ${t === 'system' ? 'match system' : t}`);
  redrawAll();
}
menu($('#themeBtn'), $('#themeMenu'));
document.querySelectorAll('#themeMenu button').forEach(b => b.addEventListener('click', () => applyTheme(b.dataset.theme)));
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => redrawAll());
function redrawAll() { try { drawGraph(); renderLibrary(); } catch { /* first paint happens after boot */ } }

// ---------------------------------------------------------------------------------------------------------
// HID log
const logLines = [];
const stamp = () => new Date().toISOString().slice(11, 23);
function log(dir, id, d) {
  logLines.push(`${stamp()} ${dir} ${id.toString(16).padStart(2, '0')} ${hex(d).replace(/( 00)+$/, '')}`);
  if (logLines.length > 400) logLines.shift();
  const pre = document.querySelector('#logPre'); if (pre) pre.textContent = logLines.join('\n');
}
const note = msg => { logLines.push(`${stamp()} -- ${msg}`); if (logLines.length > 400) logLines.shift(); };

// ---------------------------------------------------------------------------------------------------------
// Library
const lib = $('#library'), scrim = $('#scrim');
const openLib = open => { lib.classList.toggle('open', open); scrim.hidden = !open; };
$('#openLibrary').onclick = () => openLib(true);
$('#closeLibrary').onclick = () => openLib(false);
scrim.onclick = () => openLib(false);

function libItem(p) {
  const c = el('canvas', { 'aria-hidden': 'true' });
  const pick = () => { S.currentId = p.id; selected = 0; save(); openLib(false); renderAll(); };
  const li = el('li', {}, el('div', {
    class: 'lib-item', role: 'button', tabindex: '0', 'aria-current': String(p.id === S.currentId),
    onclick: pick, onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(); } },
  },
  el('span', { class: 'pic' }, icon('p-' + iconOf(p))),
  el('span', {}, el('div', { class: 'nm' }, p.name || 'Untitled'),
    el('div', { class: 'sub' }, isOnDac(p) ? el('span', { class: 'badge' }, icon('i-check'), 'On DAC') : (p.sub || `${p.bands.filter(b => b.enabled !== false).length} bands`))),
  c));
  requestAnimationFrame(() => miniCurve(c, p.bands, targetDev().shelfForm));
  return li;
}
function renderLibrary() {
  const active = S.profiles.filter(p => !p.archived), arch = S.profiles.filter(p => p.archived);
  $('#libList').replaceChildren(...active.map(libItem));
  $('#archList').replaceChildren(...arch.map(p => {
    const li = libItem(p);
    li.firstChild.append(el('button', { class: 'btn ghost small', onclick: e => { e.stopPropagation(); p.archived = false; save(); renderLibrary(); } }, 'Restore'));
    return li;
  }));
  $('#archWrap').hidden = !arch.length;
}
function addProfile(p) {
  const n = { id: uid(), icon: 'headphones', sub: '', preampMode: 'auto', preamp: 0, bands: [], ...p };
  S.profiles.unshift(n); S.currentId = n.id; selected = 0; save(); return n;
}
$('#newProfile').onclick = () => { addProfile({ name: 'New profile' }); renderAll(); openLib(false); $('#profName').focus(); $('#profName').select(); };
$('#importText').onclick = () => {
  const name = el('input', { type: 'text', placeholder: 'Profile name, e.g. the IEM it is for' });
  const ta = el('textarea', { placeholder: 'Preamp: -6.2 dB\nFilter 1: ON PK Fc 105 Hz Gain -2.3 dB Q 0.70\n…', 'aria-label': 'EQ text' });
  textSheet('Import EQ text', [
    el('p', { class: 'muted' }, 'Paste Equalizer APO, AutoEQ or squig.link parametric text, or JSON. Two-channel files use the first channel.'),
    el('label', { class: 'field' }, el('span', {}, 'Name'), name), ta,
    el('div', {}, el('button', { class: 'btn small', onclick: async () => { const f = await pickFile('.txt,.json,.csv'); if (f) { ta.value = f.text; name.value ||= f.name.replace(/\.[^.]+$/, ''); } } }, icon('i-upload'), 'Choose file…')),
  ], [{ label: 'Import', primary: true, fn: () => {
    try {
      const r = parseEqText(ta.value);
      const p = addProfile({ name: name.value.trim() || 'Imported', sub: r.channels > 1 ? 'Imported (first channel)' : 'Imported', bands: r.bands, preamp: r.preamp, preampMode: 'auto' });
      const iss = profileIssues(targetDev(), p);
      renderAll(); openLib(false);
      toast(`Imported ${r.bands.length} bands` + (iss.length ? ` — check the notes under the bands` : ''));
    } catch (e) { toast(e.message); return false; }
  } }]);
};
$('#backupBtn').onclick = () => download('kurvaeq-library.json', JSON.stringify({ app: 'KurvaEQ', version: 1, profiles: S.profiles }, null, 1), 'application/json');
$('#restoreBtn').onclick = async () => {
  const f = await pickFile('.json'); if (!f) return;
  try {
    const j = JSON.parse(f.text);
    const ps = (j.profiles || []).filter(p => Array.isArray(p.bands)).map(p => ({ ...p, id: uid() }));
    S.profiles.push(...ps); save(); renderLibrary(); toast(`Added ${ps.length} profiles from the backup`);
  } catch (e) { toast('That file is not a KurvaEQ backup: ' + e.message); }
};

// ---------------------------------------------------------------------------------------------------------
// Profile header
$('#profName').addEventListener('input', e => { cur().name = e.target.value.slice(0, 40); save(); renderLibrary(); });
$('#profName').addEventListener('blur', e => { if (!e.target.value.trim()) { cur().name = 'Untitled'; e.target.value = 'Untitled'; save(); renderLibrary(); } });
$('#profSub').addEventListener('input', e => { cur().sub = e.target.value.slice(0, 60); save(); renderLibrary(); });
[$('#profName'), $('#profSub')].forEach(i => i.addEventListener('keydown', e => { if (e.key === 'Enter') e.target.blur(); }));
$('#profIcon').onclick = () => {
  const p = cur();
  const grid = el('div', { class: 'icons', role: 'group', 'aria-label': 'Icons' }, PROFILE_ICONS.map(k => el('button', {
    'aria-pressed': String(iconOf(p) === k), 'aria-label': k,
    onclick: () => { p.icon = k; save(); renderAll(); $('#textSheet').close(); },
  }, icon('p-' + k))));
  textSheet('Profile icon', [grid]);
};
$('#undo').onclick = () => undo(-1);
$('#redo').onclick = () => undo(1);
menu($('#profMenuBtn'), $('#profMenu'));
$('#profMenu').addEventListener('click', e => {
  const act = e.target.closest('button')?.dataset.act, p = cur();
  if (!act) return;
  const apo = () => toApo(p, effectivePreamp(p, targetDev().shelfForm));
  if (act === 'duplicate') { const n = { ...structuredClone(p), id: uid(), name: `${p.name} copy`, archived: false }; S.profiles.splice(S.profiles.indexOf(p), 0, n); S.currentId = n.id; save(); renderAll(); }
  if (act === 'copyApo') navigator.clipboard?.writeText(apo()).then(() => toast('APO text copied'), () => toast('Copy was blocked by the browser'));
  if (act === 'exportApo') download(`${(p.name || 'profile').replace(/[^\w-]+/g, '_')}.txt`, apo());
  if (act === 'archive' || act === 'delete') {
    if (S.profiles.filter(x => !x.archived).length <= 1) return toast('Keep at least one profile. Create another first.');
    const i = S.profiles.indexOf(p);
    if (act === 'archive') p.archived = true; else S.profiles.splice(i, 1);
    S.currentId = S.profiles.find(x => !x.archived).id; selected = 0; save(); renderAll();
    toast(`${act === 'archive' ? 'Archived' : 'Deleted'} “${p.name}”`, { label: 'Undo', fn: () => {
      if (act === 'archive') p.archived = false; else S.profiles.splice(i, 0, p);
      S.currentId = p.id; save(); renderAll();
    } }, 6000);
  }
});

// ---------------------------------------------------------------------------------------------------------
// Graph
const graph = new Graph($('#graph'), {
  select: i => { selected = i; renderEditor(); },
  drag: (i, f, g) => mutate(p => {
    const d = targetDev(), b = p.bands[i];
    b.freq = Math.round(clamp(f, d.freq[0], d.freq[1]));
    if (!isPass(b.type)) b.gain = r1(clamp(g, d.gain[0], d.gain[1]));
  }, 'drag' + i),
  q: (i, q) => mutate(p => { const b = p.bands[i]; const [a, z] = qRange(targetDev(), b.type); b.q = Math.round(clamp(q, a, z) * 100) / 100; }, 'q' + i),
  add: (f, g) => addBand(f, g),
  remove: i => removeBand(i),
});

function targetPts() {
  const t = S.tune;
  if (t.tgtKind === 'flat') return makeTarget('flat', 0, 0);
  if (t.tgtKind === 'file' && t.tgt) return t.tgt;
  return makeTarget('custom', t.bass, t.tilt);
}
function overlays() {
  const t = S.tune; if (!t.meas) return [];
  const m = normalise(t.meas), tg = normalise(targetPts());
  const p = cur(), d = targetDev();
  const grid = [...Array(200)].map((_, i) => 20 * Math.pow(1000, i / 199));
  const eq = eqCurve(p.bands, grid, d.shelfForm);
  const res = f => sampleCurve(m, f) + eq[clamp(Math.round(Math.log(f / 20) / Math.log(1000) * 199), 0, 199)];
  return [
    { fn: f => sampleCurve(m, f), color: cssColor('--meas'), width: 1.5 },
    { fn: f => sampleCurve(tg, f), color: cssColor('--target'), width: 1.5, dash: [6, 4] },
    { fn: res, color: cssColor('--result'), width: 2 },
  ];
}
function renderLegend() {
  const items = [['EQ curve', '--curve']];
  if (S.tune.meas) items.push(['Measurement', '--meas'], ['Target', '--target', 'dash'], ['Measurement + EQ', '--result']);
  $('#legend').replaceChildren(...items.map(([t, c, cls]) => { const s = el('span', { class: cls }, t); s.style.setProperty('--c', `var(${c})`); return s; }));
}

// ---------------------------------------------------------------------------------------------------------
// Bands
function addBand(f = 1000, g = 0) {
  const d = targetDev(), p = cur();
  if (p.bands.length >= d.bands) return toast(`${d.name} has ${d.bands} bands; this profile already uses all of them.`);
  mutate(p => { p.bands.push({ type: 'PK', freq: Math.round(clamp(f, d.freq[0], d.freq[1])), gain: r1(clamp(g, d.gain[0], d.gain[1])), q: 1, enabled: true }); });
  selected = cur().bands.length - 1; renderEditor();
}
function removeBand(i) {
  mutate(p => { p.bands.splice(i, 1); });
  selected = clamp(selected, 0, Math.max(0, cur().bands.length - 1)); renderEditor();
  toast(`Removed band ${i + 1}`, { label: 'Undo', fn: () => undo(-1) });
}
function setField(i, field, raw) {
  const d = targetDev(), v = parseFloat(String(raw).replace(',', '.').replace(/k$/i, 'e3'));
  if (!Number.isFinite(v)) { renderEditor(); return; }
  mutate(p => {
    const b = p.bands[i];
    if (field === 'freq') b.freq = Math.round(clamp(v, d.freq[0], d.freq[1]));
    if (field === 'gain') b.gain = r1(clamp(v, d.gain[0], d.gain[1]));
    if (field === 'q') { const [a, z] = qRange(d, b.type); b.q = Math.round(clamp(v, a, z) * 1000) / 1000; }
  });
}
const tableShape = (p, d) => JSON.stringify([d.id, selected, p.bands.map(b => [b.type, b.enabled !== false])]);
let lastShape = '';
function numCell(i, field, value, unit, min, max, step, label, disabled) {
  const inp = el('input', { type: 'number', inputmode: 'decimal', value, min, max, step, 'data-k': `${i}.${field}`, 'aria-label': `Band ${i + 1} ${label}`, disabled, title: `${min} to ${max}` });
  inp.addEventListener('focus', () => { if (selected !== i) { selected = i; syncSelection(); } });
  inp.addEventListener('change', () => setField(i, field, inp.value));
  inp.addEventListener('keydown', e => { if (e.key === 'Enter') inp.blur(); });
  return el('label', { class: 'num' }, el('span', { class: 'bt-lbl' }, label), inp, el('span', { class: 'unit' }, unit));
}
function renderBands() {
  const p = cur(), d = targetDev(), box = $('#bandTable');
  $('#bandCount').textContent = `${p.bands.length} of ${d.bands}`;
  $('#addBand').disabled = p.bands.length >= d.bands;
  const shape = tableShape(p, d);
  if (shape === lastShape && box.childElementCount) { syncBandValues(); return; }
  lastShape = shape;
  const focusKey = document.activeElement?.dataset?.k;
  if (!p.bands.length) {
    box.replaceChildren(el('div', { class: 'empty' },
      el('p', {}, 'No bands yet. Double-click the graph to place one, add one below, or start from a common shape:'),
      el('div', { class: 'row-btns' }, Object.entries(QUICK_STARTS).map(([n, bands]) => el('button', { class: 'btn small', onclick: () => {
        mutate(p => { p.bands = bands.filter(b => b.type in d.types).slice(0, d.bands).map(b => ({ ...b, enabled: true })); });
        toast(`Added the ${n.toLowerCase()} shape`);
      } }, n)))));
    return;
  }
  const head = el('div', { class: 'bt-row head', role: 'row' },
    el('span', { role: 'columnheader' }, '#'), el('span', { role: 'columnheader', title: 'On' }, 'On'), el('span', { role: 'columnheader' }, 'Type'),
    el('span', { role: 'columnheader', class: 'r' }, 'Frequency'), el('span', { role: 'columnheader', class: 'r' }, 'Gain'), el('span', { role: 'columnheader', class: 'r' }, 'Q'), el('span'));
  const rows = p.bands.map((b, i) => {
    const types = Object.keys(TYPE_NAMES).filter(t => t in d.types || t === b.type);
    const sel = el('select', { 'aria-label': `Band ${i + 1} type`, 'data-k': `${i}.type` }, types.map(t => el('option', { value: t, selected: t === b.type, disabled: !(t in d.types) }, label(t))));
    sel.addEventListener('focus', () => { if (selected !== i) { selected = i; syncSelection(); } });
    sel.addEventListener('change', () => mutate(p => { const x = p.bands[i]; x.type = sel.value; const [qa, qb] = qRange(d, x.type); x.q = clamp(x.q, qa, qb); if (isPass(x.type)) x.gain = 0; }));
    const on = el('input', { type: 'checkbox', checked: b.enabled !== false, 'aria-label': `Band ${i + 1} on`, 'data-k': `${i}.on` });
    on.addEventListener('change', () => mutate(p => { p.bands[i].enabled = on.checked; }));
    const [qa, qb] = qRange(d, b.type);
    return el('div', { class: 'bt-row' + (i === selected ? ' sel' : '') + (b.enabled === false ? ' off' : ''), role: 'row', 'data-i': i },
      el('span', { class: 'c-i' }, el('button', { class: 'idx', 'aria-label': `Select band ${i + 1}`, onclick: () => { selected = i; syncSelection(); } }, String(i + 1))),
      el('span', { class: 'c-o' }, on),
      el('span', { class: 'c-t' }, sel),
      el('span', { class: 'c-f' },
        numCell(i, 'freq', Math.round(b.freq), 'Hz', d.freq[0], d.freq[1], 1, 'Frequency'),
        numCell(i, 'gain', isPass(b.type) ? '' : b.gain.toFixed(1), 'dB', d.gain[0], d.gain[1], 0.1, 'Gain', isPass(b.type)),
        numCell(i, 'q', (+b.q).toFixed(2), '', qa, qb, 0.01, 'Q')),
      el('span', { class: 'c-x' }, el('button', { class: 'icon-btn', 'aria-label': `Remove band ${i + 1}`, onclick: () => removeBand(i) }, icon('i-trash'))));
  });
  box.replaceChildren(head, ...rows);
  if (focusKey) box.querySelector(`[data-k="${focusKey}"]`)?.focus();
}
const label = t => ({ PK: 'Peak', LS: 'Low shelf', HS: 'High shelf', LP: 'Low pass', HP: 'High pass', BP: 'Band pass', AP: 'All pass' }[t]);
function syncBandValues() {
  const p = cur();
  p.bands.forEach((b, i) => {
    const set = (f, v) => { const inp = $(`#bandTable [data-k="${i}.${f}"]`); if (inp && inp !== document.activeElement) inp.value = v; };
    set('freq', Math.round(b.freq)); if (!isPass(b.type)) set('gain', b.gain.toFixed(1)); set('q', (+b.q).toFixed(2));
  });
}
function syncSelection() {
  document.querySelectorAll('#bandTable .bt-row[data-i]').forEach(r => r.classList.toggle('sel', +r.dataset.i === selected));
  lastShape = tableShape(cur(), targetDev());
  drawGraph();
}

// ---------------------------------------------------------------------------------------------------------
// Preamp, notices, send bar
function renderPreamp() {
  const p = cur(), d = targetDev(), auto = (p.preampMode || 'auto') === 'auto';
  const pre = effectivePreamp(p, d.shelfForm);
  document.querySelectorAll('#preMode button').forEach(b => b.setAttribute('aria-checked', String(b.dataset.m === (auto ? 'auto' : 'manual'))));
  const inp = $('#preVal');
  inp.disabled = auto; inp.min = Math.max(d.preamp.min, -30); inp.max = Math.max(d.preamp.max, 0);
  if (inp !== document.activeElement) inp.value = pre.toFixed(1);
  const whole = d.preamp.whole && Math.floor(pre + 1e-6) !== pre ? ` ${d.name} uses whole dB, so it gets ${fmtG(Math.floor(pre + 1e-6))} dB.` : '';
  $('#preHint').textContent = !d.preamp.writable ? `${d.name} keeps its own preamp.` : (auto ? (pre < 0 ? 'Lowered just enough that the biggest boost cannot clip.' : 'No boost in this curve, so no headroom is needed.') : 'Set by hand.') + whole;
}
document.querySelectorAll('#preMode button').forEach(b => b.onclick = () => mutate(p => {
  if (b.dataset.m === 'manual' && p.preampMode !== 'manual') p.preamp = Math.floor(autoPreamp(p.bands, targetDev().shelfForm) * 2) / 2;
  p.preampMode = b.dataset.m;
}));
$('#preVal').addEventListener('change', e => { const v = parseFloat(e.target.value); if (Number.isFinite(v)) mutate(p => { const d = targetDev(); p.preamp = clamp(r1(v), Math.max(d.preamp.min, -30), Math.max(d.preamp.max, 0)); }); });

function renderNotice() {
  const p = cur(), d = targetDev(), box = $('#issues');
  const iss = profileIssues(d, p);
  if (iss.length) {
    box.className = 'notice'; box.hidden = false;
    box.replaceChildren(icon('i-alert'), el('div', {}, el('p', {}, `Fix before sending to ${d.name}:`), el('ul', {}, iss.map(x => el('li', {}, x)))));
  } else if (conn.dev && d.note && (d.noteScope !== 'android' || AndroidTransport.available())) {
    box.className = 'notice warn'; box.hidden = false;
    box.replaceChildren(icon('i-alert'), el('p', {}, d.note));
  } else box.hidden = true;
}

function renderSendbar() {
  const p = cur(), d = conn.dev, tgt = $('#sendTarget'), btn = $('#sendBtn'), txt = $('#sendTxt');
  if (conn.busy) return;
  btn.className = 'send-btn';
  if (!d) {
    tgt.replaceChildren(el('span', {}, `Editing for `, el('b', {}, targetDev().name), '. Connect a DAC to send.'));
    btn.classList.add('idle'); txt.replaceChildren(icon('i-usb'), 'Connect DAC');
    return;
  }
  const on = isOnDac(p);
  if (d.family === 'fiio' && d.slots.user.length > 1) {
    const sel = el('select', { 'aria-label': 'Send to slot' }, d.slots.user.map(s => el('option', { value: s, selected: s === conn.slot }, `${slotLabel(s)}${slotName(s) !== slotLabel(s) ? ` · ${slotName(s)}` : ''}${s === conn.state?.slot ? ' (active)' : ''}`)));
    sel.onchange = () => { conn.slot = +sel.value; renderSendbar(); renderLibrary(); };
    tgt.replaceChildren(el('span', {}, 'Send to'), sel, on ? el('span', { class: 'ok' }, icon('i-check'), 'On DAC') : '');
  } else {
    tgt.replaceChildren(el('span', {}, 'Sends to ', el('b', {}, d.name)), on ? el('span', { class: 'ok' }, icon('i-check'), 'On DAC') : '');
  }
  if (on) { btn.classList.add('done'); txt.replaceChildren(icon('i-check'), 'Sent · hold to resend'); }
  else txt.replaceChildren('Hold to send');
}

{
  const btn = $('#sendBtn'); let t = null, startedAt = 0;
  const cancel = () => {
    if (t && Date.now() - startedAt < 650) toast('Keep holding to send. The hold keeps a stray tap from writing to the DAC.');
    clearTimeout(t); t = null; btn.classList.remove('holding');
  };
  const start = () => {
    if (conn.busy || t || !conn.dev) return;
    btn.classList.add('holding'); startedAt = Date.now();
    t = setTimeout(() => { t = null; btn.classList.remove('holding'); sendNow(); }, 700);
  };
  btn.addEventListener('pointerdown', e => { if (e.button || !conn.dev) return; btn.setPointerCapture(e.pointerId); start(); });
  btn.addEventListener('pointerup', cancel); btn.addEventListener('pointercancel', cancel);
  btn.addEventListener('pointerleave', () => { if (t) cancel(); });
  btn.addEventListener('keydown', e => {
    if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) { e.preventDefault(); if (!conn.dev) openDacSheet(); else start(); }
  });
  btn.addEventListener('keyup', e => { if (e.key === ' ' || e.key === 'Enter') cancel(); });
  btn.addEventListener('click', () => { if (!conn.dev && !conn.busy) openDacSheet(); });
}

async function sendNow() {
  const p = cur(), d = conn.dev;
  const iss = profileIssues(d, p);
  if (iss.length) return toast(`Not sent. ${iss[0]}`);
  const btn = $('#sendBtn'), fill = btn.querySelector('.fill'), txt = $('#sendTxt');
  conn.busy = true; btn.className = 'send-btn busy'; setStatus();
  const prog = (a, b) => { fill.style.width = (a / b * 100) + '%'; txt.replaceChildren(a >= b - 1 ? 'Verifying…' : 'Sending…'); };
  prog(0, 1);
  try {
    const r = d.family === 'walkplay' ? await conn.session.write(p, prog) : await conn.session.write(p, conn.slot, prog);
    conn.state = r.state || conn.state;
    if (r.ok) {
      S.onDac = { devId: d.id, profileId: p.id, hash: hashOf(p), slot: conn.slot };
      if (d.family === 'fiio' && d.slots.names !== 'none' && !r.pending) {
        try { const nm = await conn.session.rename(conn.slot, p.name); conn.state.names = { ...(conn.state.names || {}), [conn.slot]: nm }; } catch (e) { note('rename: ' + e.message); }
      }
      save();
      toast(r.pending ? r.warnings[r.warnings.length - 1] : `Sent and verified. Safe to unplug.${r.warnings.length ? ' ' + r.warnings[0] : ''}`, null, 5000);
    } else toast(`Sent, but the read-back did not match (${r.problems.join(', ')}). Hold to send again.`, null, 7000);
  } catch (e) {
    note('send error: ' + e.message);
    toast(`Not sent: ${e.message}`, null, 7000);
  } finally {
    conn.busy = false; fill.style.width = ''; setStatus(); renderAll();
  }
}

// ---------------------------------------------------------------------------------------------------------
// Measurement & AutoEQ
$('#measToggle').onclick = () => {
  const p = $('#measPanel'), open = p.hidden;
  p.hidden = !open; $('#measToggle').setAttribute('aria-expanded', String(open));
  renderMeas();
};
function renderMeas() {
  const t = S.tune, d = targetDev();
  $('#measInfo').textContent = t.meas ? `${t.measName || 'Measurement'} · ${t.meas.length} points` : 'Load a frequency response (CSV or TXT with “frequency, dB” lines) from squig.link, REW or AutoEQ to see your IEM against a target.';
  $('#clearMeas').hidden = !t.meas;
  document.querySelectorAll('#tgtKind button').forEach(b => b.setAttribute('aria-checked', String(b.dataset.k === t.tgtKind)));
  $('#bassField').hidden = $('#tiltField').hidden = t.tgtKind !== 'custom';
  $('#tgtFileRow').hidden = t.tgtKind !== 'file';
  $('#tgtInfo').textContent = t.tgt ? t.tgtName : 'No target file yet';
  $('#tgtBass').value = t.bass; $('#bassVal').textContent = fmtG(t.bass);
  $('#tgtTilt').value = t.tilt; $('#tiltVal').textContent = fmtG(t.tilt);
  const ab = $('#aeBands'); ab.max = d.bands; S.ae.bands = clamp(S.ae.bands || d.bands, 1, d.bands); ab.value = S.ae.bands; $('#aeBandsVal').textContent = S.ae.bands;
  const bo = $('#aeBoost'); bo.max = d.gain[1]; bo.value = Math.min(S.ae.boost, d.gain[1]); $('#aeBoostVal').textContent = fmtG(+bo.value);
  $('#aeShelves').checked = S.ae.shelves !== false;
  $('#runAe').disabled = !t.meas;
}
async function loadMeas(text, name) {
  try { S.tune.meas = parseFr(text); S.tune.measName = name; save(); renderEditor(); renderMeas(); toast('Measurement loaded'); }
  catch (e) { toast(e.message); return false; }
}
$('#loadMeas').onclick = async () => { const f = await pickFile('.csv,.txt'); if (f) loadMeas(f.text, f.name.replace(/\.[^.]+$/, '')); };
$('#pasteMeas').onclick = () => {
  const ta = el('textarea', { placeholder: '20, 95.1\n21, 95.3\n…', 'aria-label': 'Frequency response' });
  textSheet('Paste a frequency response', [el('p', { class: 'muted' }, 'One “frequency, dB” pair per line. Headers are skipped.'), ta],
    [{ label: 'Load', primary: true, fn: () => loadMeas(ta.value, 'Pasted measurement') }]);
};
$('#clearMeas').onclick = () => { S.tune.meas = null; save(); renderEditor(); renderMeas(); };
document.querySelectorAll('#tgtKind button').forEach(b => b.onclick = () => { S.tune.tgtKind = b.dataset.k; save(); renderMeas(); drawGraph(); });
$('#tgtBass').oninput = e => { S.tune.bass = +e.target.value; save(); renderMeas(); drawGraph(); };
$('#tgtTilt').oninput = e => { S.tune.tilt = +e.target.value; save(); renderMeas(); drawGraph(); };
$('#loadTgt').onclick = async () => {
  const f = await pickFile('.csv,.txt'); if (!f) return;
  try { S.tune.tgt = parseFr(f.text); S.tune.tgtName = f.name; save(); renderMeas(); drawGraph(); } catch (e) { toast(e.message); }
};
$('#aeBands').oninput = e => { S.ae.bands = +e.target.value; save(); renderMeas(); };
$('#aeBoost').oninput = e => { S.ae.boost = +e.target.value; save(); renderMeas(); };
$('#aeShelves').onchange = e => { S.ae.shelves = e.target.checked; save(); };
$('#runAe').onclick = () => {
  if (!S.tune.meas) return;
  const d = targetDev();
  const r = autoEq(d, S.tune.meas, targetPts(), { bands: S.ae.bands, maxBoost: S.ae.boost, shelves: S.ae.shelves !== false });
  addProfile({ name: (S.tune.measName || 'AutoEQ').slice(0, 40), sub: `AutoEQ for ${d.name}`, bands: r.bands, preampMode: 'auto' });
  $('#aeInfo').textContent = `New profile with ${r.bands.length} bands; remaining error ±${r.rms.toFixed(2)} dB RMS.`;
  renderAll();
};

// ---------------------------------------------------------------------------------------------------------
// DAC connection and sheet
function setStatus() {
  const dot = $('#dacDot'), lbl = $('#dacLabel');
  dot.className = 'dot' + (conn.busy ? ' busy' : conn.dev ? ' on' : '');
  lbl.textContent = conn.busy ? 'Working…' : conn.dev ? conn.dev.name + (conn.dev.family === 'fiio' && conn.state ? ` · ${slotName(conn.state.slot)}` : '') : 'Connect DAC';
}
$('#dacBtn').onclick = () => openDacSheet();
function openDacSheet() { renderDacSheet(); const d = $('#dacSheet'); if (!d.open) d.showModal(); }

function devTable() {
  return el('table', { class: 'devs' },
    el('thead', {}, el('tr', {}, el('th', {}, 'DAC'), el('th', {}, 'Bands'), el('th', {}, 'Gain range'))),
    el('tbody', {}, DEVICES.map(d => el('tr', {}, el('td', {}, d.name, d.experimental ? el('span', { class: 'muted' }, ' (experimental)') : ''), el('td', { class: 'n' }, String(d.bands)), el('td', {}, `${d.gain[0]} to +${d.gain[1]} dB`)))));
}
function limitsText(d) {
  return `${d.bands} bands · ${Object.keys(d.types).map(label).join(', ')} · gain ${d.gain[0]} to +${d.gain[1]} dB · preamp ${d.preamp.writable ? `${d.preamp.min} to ${d.preamp.max} dB${d.preamp.whole ? ', whole dB' : ''}` : 'fixed'}`;
}
function renderDacSheet() {
  const body = $('#dacBody'), sections = [];
  if (!conn.dev) {
    const hasHid = WebHidTransport.available(), android = AndroidTransport.available();
    sections.push(el('div', { class: 'sec' },
      el('h3', {}, 'Connect'),
      el('p', {}, hasHid || android ? 'Plug in your DAC, then connect. Nothing is written until you hold Send.' : 'This browser cannot talk to USB devices. Use Chrome or Edge on a computer, or the KurvaEQ Android app.'),
      el('div', {}, el('button', { class: 'btn primary', disabled: !(hasHid || android), onclick: connect }, icon('i-usb'), 'Connect DAC'))));
    const sel = el('select', { 'aria-label': 'DAC' }, DEVICES.map(d => el('option', { value: d.id, selected: d.id === targetDev().id }, d.name)));
    const info = el('p', { class: 'fine' }, limitsText(targetDev()));
    sel.onchange = () => { S.targetDevId = sel.value; save(); info.textContent = limitsText(targetDev()); renderAll(); };
    sections.push(el('div', { class: 'sec' },
      el('h3', {}, 'Editing for'),
      el('p', { class: 'muted' }, 'Pick your DAC so the editor shows its limits before you connect.'),
      sel, info,
      el('div', {}, el('button', { class: 'btn small', onclick: () => { const d = targetDev(); attach(new SimTransport(d), d); } }, 'Try a demo DAC'))));
    sections.push(el('details', { class: 'more' }, el('summary', {}, 'Supported DACs'), devTable()));
  } else {
    const d = conn.dev, s = conn.state || {};
    const kv = el('dl', { class: 'kv' });
    const add = (k, v) => kv.append(el('dt', {}, k), el('dd', {}, v));
    add('Connection', conn.transport.info.kind);
    add('USB ID', `${conn.transport.info.vid.toString(16).padStart(4, '0')}:${conn.transport.info.pid.toString(16).padStart(4, '0')}`);
    if (s.version) add('Firmware', s.version);
    if (s.family === 'fiio') add('Active slot', slotName(s.slot));
    if (s.family === 'walkplay') add('DAC preamp', `${fmtG(s.preamp)} dB`);
    if (s.family === 'fiio' && !s.bypass) add('DAC preamp', `${fmtG((s.preamp10 - d.preamp.offset * 10) / 10)} dB`);
    sections.push(el('div', { class: 'devcard' }, el('div', { class: 'name' }, el('span', { class: 'dot on' }), d.name), el('div', { class: 'fine' }, limitsText(d)), kv));
    sections.push(importSection());
    sections.push(el('div', { class: 'sheet-actions' }, el('button', { class: 'btn', onclick: () => detach() }, 'Disconnect')));
  }
  sections.push(el('details', { class: 'more' }, el('summary', {}, 'HID log'), el('pre', { class: 'log', id: 'logPre' }, logLines.join('\n') || 'Nothing yet.'),
    el('div', {}, el('button', { class: 'btn small', onclick: () => navigator.clipboard?.writeText(logLines.join('\n')).then(() => toast('Log copied')) }, icon('i-copy'), 'Copy log'))));
  sections.push(el('p', { class: 'fine' }, 'Unofficial; not affiliated with CrinEar, FiiO, SnowSky, TRN, TANCHJIM, EPZ or Moondrop. Protocols from the open-source Contour (Apache-2.0) and devicePEQ (0BSD) projects.'));
  body.replaceChildren(...sections);
}

function importSection() {
  const d = conn.dev, s = conn.state || {};
  const sec = el('div', { class: 'sec' }, el('h3', {}, 'Profiles on this DAC'));
  const bar = el('div', { class: 'progress', hidden: true }, el('i'));
  const setProg = f => { bar.hidden = false; bar.firstChild.style.width = `${Math.round(f * 100)}%`; };
  if (d.family === 'walkplay') {
    sec.append(el('p', {}, `${d.name} holds one EQ. Import it to edit or keep it in your library.`), bar,
      el('div', {}, el('button', { class: 'btn primary', onclick: async e => {
        e.target.disabled = true; setProg(0.3);
        await withBusy(async () => {
          const st = await conn.session.read(); conn.state = st; setProg(1);
          const conv = WP.toProfile(d, st);
          const p = addProfile({ name: `${d.name} EQ`, sub: `Imported from ${d.name}`, bands: conv.bands, preamp: conv.preamp, preampMode: 'manual' });
          S.onDac = { devId: d.id, profileId: p.id, hash: hashOf(p), slot: null }; save();
          toast(`Imported the DAC's EQ (${conv.bands.length} bands)`);
        });
        renderAll(); renderDacSheet();
      } }, icon('i-download'), 'Import current EQ')));
    return sec;
  }
  const checks = {};
  const list = el('div', { class: 'slot-list' }, d.slots.user.map(slot => {
    const cb = el('input', { type: 'checkbox', checked: true, 'aria-label': `Import ${slotLabel(slot)}` });
    checks[slot] = cb;
    const row = el('label', { class: 'slot-row' }, cb, el('span', { class: 'lbl' }, slotLabel(slot)), (s.names?.[slot] && s.names[slot] !== slotLabel(slot)) ? el('span', { class: 'nm' }, s.names[slot]) : el('span', { class: 'nm muted' }, 'No name'),
      el('span', {}, slot === s.slot ? el('span', { class: 'act' }, 'Active') : '',
        d.slots.names !== 'none' ? el('button', { class: 'btn ghost small', onclick: e => { e.preventDefault(); renameSlot(slot); } }, 'Rename') : ''));
    return row;
  }));
  const go = el('button', { class: 'btn primary', onclick: async () => {
    const slots = d.slots.user.filter(x => checks[x].checked);
    if (!slots.length) return toast('Tick at least one slot to import.');
    go.disabled = true;
    await withBusy(async () => {
      const got = await conn.session.readSlots(slots, (a, b) => setProg(b ? a / b : 1));
      const added = [];
      for (const g of [...got].reverse()) { // newest first in the library, so add the last slot first
        const conv = FI.toProfile(d, g.state);
        const p = addProfile({ name: g.name || slotLabel(g.slot), sub: `${d.name} · ${slotLabel(g.slot)}`, bands: conv.bands, preamp: conv.preamp, preampMode: 'manual' });
        added.push(p);
        if (g.slot === conn.state?.slot) { S.onDac = { devId: d.id, profileId: p.id, hash: hashOf(p), slot: g.slot }; conn.slot = g.slot; }
      }
      if (added.length) S.currentId = added[added.length - 1].id; // the lowest slot, now at the top
      save();
      toast(`Imported ${added.length} profile${added.length === 1 ? '' : 's'} from ${d.name}. The DAC is back on ${slotName(conn.state?.slot)}.`, null, 6000);
    });
    renderAll(); renderDacSheet();
  } }, icon('i-download'), 'Import selected');
  sec.append(el('p', { class: 'muted' }, `Reading a slot that is not active switches the DAC to it for a moment, so the sound changes briefly. The active slot is restored afterwards.`), list, bar, el('div', {}, go));
  return sec;
}
async function withBusy(fn) {
  conn.busy = true; setStatus();
  try { await fn(); } catch (e) { note('error: ' + e.message); toast(e.message, null, 7000); }
  finally { conn.busy = false; setStatus(); }
}
function renameSlot(slot) {
  const inp = el('input', { type: 'text', value: conn.state?.names?.[slot] || '', maxlength: conn.dev.slots.nameLength, 'aria-label': 'Slot name' });
  textSheet(`Rename ${slotLabel(slot)}`, [el('p', { class: 'muted' }, `Up to ${conn.dev.slots.nameLength} characters, A–Z and 0–9. The name is saved on the DAC.`), inp],
    [{ label: 'Save to DAC', primary: true, fn: async () => {
      try { const n = await conn.session.rename(slot, inp.value); conn.state.names = { ...(conn.state.names || {}), [slot]: n }; renderDacSheet(); renderSendbar(); setStatus(); toast('Name saved on the DAC'); }
      catch (e) { toast(e.message); return false; }
    } }]);
}

async function attach(transport, dev) {
  if (!dev) { toast('This DAC is not supported yet.'); return; }
  const link = new Link(transport, log);
  Object.assign(conn, { dev, transport, link, session: dev.family === 'walkplay' ? new WP.WalkPlaySession(dev, link) : new FI.FiioSession(dev, link) });
  transport.onDetach = () => detach('DAC unplugged');
  S.targetDevId = dev.id; save();
  note(`connected ${dev.name} via ${transport.info.kind}`);
  await withBusy(async () => {
    const st = await conn.session.read(); conn.state = st;
    if (dev.family === 'fiio') conn.slot = dev.slots.user.includes(st.slot) ? st.slot : dev.slots.user[0];
  });
  renderAll(); if ($('#dacSheet').open) renderDacSheet();
}
async function detach(msg) {
  try { await conn.transport?.close(); } catch {}
  Object.assign(conn, { dev: null, transport: null, link: null, session: null, state: null, busy: false, slot: null });
  renderAll(); if ($('#dacSheet').open) renderDacSheet();
  if (msg) toast(msg);
}
async function connect() {
  try {
    if (AndroidTransport.available()) {
      const list = AndroidTransport.list();
      if (!list.length) return toast('No supported DAC found on USB. Check the OTG adapter and cable.');
      const r = await AndroidTransport.connect(list[0].id);
      return attach(r.transport, r.dev);
    }
    const r = await WebHidTransport.request();
    if (!r) return toast('No DAC was chosen.');
    await attach(r.transport, r.dev);
  } catch (e) { if (e.name !== 'NotFoundError') toast(`Could not connect: ${e.message}`); }
}
if (WebHidTransport.available()) {
  navigator.hid.addEventListener('disconnect', e => { if (conn.transport && conn.transport.h === e.device) detach('DAC unplugged'); });
  navigator.hid.addEventListener('connect', async () => { if (!conn.dev) { const r = await WebHidTransport.granted().catch(() => null); if (r) attach(r.transport, r.dev); } });
  WebHidTransport.granted().then(r => { if (r) attach(r.transport, r.dev); }).catch(() => {});
}
window.__contourAttached = () => { if (!conn.dev && AndroidTransport.available()) connect(); };

// ---------------------------------------------------------------------------------------------------------
// Render
function drawGraph() {
  const p = cur(), d = targetDev();
  graph.set({ bands: p.bands, selected: p.bands.length ? selected : -1, shelfForm: d.shelfForm, overlays: overlays() });
}
function renderEditor() {
  const p = cur(); if (!p) return;
  if (document.activeElement !== $('#profName')) $('#profName').value = p.name || '';
  if (document.activeElement !== $('#profSub')) $('#profSub').value = p.sub || '';
  $('#profIcon').replaceChildren(icon('p-' + iconOf(p)));
  const h = hist[p.id];
  $('#undo').disabled = !h || !h.undo.length; $('#redo').disabled = !h || !h.redo.length;
  selected = clamp(selected, 0, Math.max(0, p.bands.length - 1));
  drawGraph(); renderLegend(); renderBands(); renderPreamp(); renderNotice(); renderSendbar();
  if (!$('#measPanel').hidden) renderMeas();
}
function renderAll() { lastShape = ''; renderLibrary(); renderEditor(); setStatus(); }

document.addEventListener('keydown', e => {
  if (e.target.closest('input, textarea, select, [contenteditable]') || document.querySelector('dialog[open]')) return;
  const k = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && k === 'z') { e.preventDefault(); undo(e.shiftKey ? 1 : -1); }
  if ((e.ctrlKey || e.metaKey) && k === 'y') { e.preventDefault(); undo(1); }
  if ((e.key === 'Delete' || e.key === 'Backspace') && cur().bands[selected]) { e.preventDefault(); removeBand(selected); }
});
$('#addBand').onclick = () => addBand();
window.addEventListener('resize', () => graph.draw());

applyTheme(currentTheme());
save(); renderAll();
