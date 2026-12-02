// Interactive frequency-response graph (canvas): drag nodes for freq/gain, wheel or pinch for Q,
// double-click empty space to add a band, double-click a node to remove it.
import { logGrid, eqCurve, sampleCurve } from './dsp.js';

const F0 = 20, F1 = 20000;

export class Graph {
  constructor(canvas, handlers = {}) {
    this.c = canvas; this.ctx = canvas.getContext('2d'); this.h = handlers;
    this.data = { bands: [], selected: -1 }; this.range = [-12, 12];
    this.grid = logGrid(320);
    this.drag = null; this.pointers = new Map();
    canvas.addEventListener('pointerdown', e => this.down(e));
    canvas.addEventListener('pointermove', e => this.move(e));
    canvas.addEventListener('pointerup', e => this.up(e));
    canvas.addEventListener('pointercancel', e => this.up(e));
    canvas.addEventListener('dblclick', e => this.dbl(e));
    canvas.addEventListener('wheel', e => this.wheel(e), { passive: false });
    new ResizeObserver(() => this.draw()).observe(canvas);
  }
  size() {
    const r = this.c.getBoundingClientRect(), dpr = window.devicePixelRatio || 1;
    if (this.c.width !== Math.round(r.width * dpr) || this.c.height !== Math.round(r.height * dpr)) {
      this.c.width = Math.round(r.width * dpr); this.c.height = Math.round(r.height * dpr);
    }
    return { w: r.width, h: r.height, dpr };
  }
  pad() { return { l: 30, r: 10, t: 20, b: 22 }; }
  x(f) { const { w } = this.size(), p = this.pad(); return p.l + (w - p.l - p.r) * Math.log(f / F0) / Math.log(F1 / F0); }
  fx(x) { const { w } = this.size(), p = this.pad(); return F0 * Math.pow(F1 / F0, (x - p.l) / (w - p.l - p.r)); }
  y(db) { const { h } = this.size(), p = this.pad(); const [a, b] = this.range; return p.t + (h - p.t - p.b) * (b - db) / (b - a); }
  dy(y) { const { h } = this.size(), p = this.pad(); const [a, b] = this.range; return b - (y - p.t) / (h - p.t - p.b) * (b - a); }

  set(data) { this.data = data; this.draw(); }

  nodePos(b) {
    const g = b.type === 'LP' || b.type === 'HP' || b.type === 'BP' || b.type === 'AP' ? 0 : b.gain;
    return [this.x(b.freq), this.y(g)];
  }

  draw() {
    const { w, h, dpr } = this.size();
    const ctx = this.ctx; if (!w) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const col = cssColor;
    const d = this.data;
    // auto range
    let lo = -12, hi = 12;
    const overlays = d.overlays || [];
    const curve = eqCurve(d.bands, this.grid, d.shelfForm);
    for (const v of curve) { lo = Math.min(lo, v - 2); hi = Math.max(hi, v + 2); }
    for (const o of overlays) for (const f of this.grid) { const v = o.fn(f); if (Number.isFinite(v)) { lo = Math.min(lo, v - 2); hi = Math.max(hi, v + 2); } }
    this.range = [Math.max(-40, Math.floor(lo / 6) * 6), Math.min(40, Math.ceil(hi / 6) * 6)];
    const p = this.pad();
    // grid
    ctx.lineWidth = 1; ctx.strokeStyle = col('--grid'); ctx.fillStyle = col('--muted'); ctx.font = '11px ' + cssFont();
    for (const f of [20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 2000, 3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000, 20000]) {
      const X = Math.round(this.x(f)) + 0.5;
      ctx.globalAlpha = [100, 1000, 10000].includes(f) ? 0.9 : 0.35;
      ctx.beginPath(); ctx.moveTo(X, p.t); ctx.lineTo(X, h - p.b); ctx.stroke();
    }
    ctx.globalAlpha = 1;
    const ticks = w < 520 ? [[100, '100'], [1000, '1K'], [10000, '10K']] : [[20, '20'], [50, '50'], [100, '100'], [200, '200'], [500, '500'], [1000, '1K'], [2000, '2K'], [5000, '5K'], [10000, '10K'], [20000, '20K']];
    for (const [f, t] of ticks) { ctx.textAlign = f === 20 ? 'left' : f === 20000 ? 'right' : 'center'; ctx.fillText(t + (f === 20000 ? ' Hz' : ''), this.x(f), h - 6); }
    ctx.textAlign = 'right'; ctx.fillText('dB', p.l - 4, 11);
    const step = this.range[1] - this.range[0] > 30 ? 12 : 6;
    for (let db = this.range[0]; db <= this.range[1]; db += step) {
      const Y = Math.round(this.y(db)) + 0.5;
      ctx.globalAlpha = db === 0 ? 0.9 : 0.35;
      ctx.beginPath(); ctx.moveTo(p.l, Y); ctx.lineTo(w - p.r, Y); ctx.stroke();
      ctx.globalAlpha = 1; ctx.textAlign = 'right'; ctx.fillText((db > 0 ? '+' : db < 0 ? '\u2212' : '') + Math.abs(db), p.l - 4, Y + 3);
    }
    // overlays
    for (const o of overlays) {
      ctx.strokeStyle = o.color; ctx.lineWidth = o.width || 1.5; ctx.setLineDash(o.dash || []);
      ctx.beginPath();
      let started = false;
      for (const f of this.grid) { const v = o.fn(f); if (!Number.isFinite(v)) continue; const X = this.x(f), Y = this.y(v); if (!started) { ctx.moveTo(X, Y); started = true; } else ctx.lineTo(X, Y); }
      ctx.stroke(); ctx.setLineDash([]);
    }
    // selected band area
    if (d.selected >= 0 && d.bands[d.selected] && !d.hideEq) {
      const sel = eqCurve([{ ...d.bands[d.selected], enabled: true }], this.grid, d.shelfForm);
      ctx.fillStyle = col('--accent-soft');
      ctx.beginPath(); ctx.moveTo(this.x(F0), this.y(0));
      this.grid.forEach((f, i) => ctx.lineTo(this.x(f), this.y(sel[i])));
      ctx.lineTo(this.x(F1), this.y(0)); ctx.closePath(); ctx.fill();
    }
    if (!d.hideEq) {
      ctx.strokeStyle = col('--curve'); ctx.lineWidth = 2.5;
      ctx.beginPath();
      this.grid.forEach((f, i) => { const X = this.x(f), Y = this.y(curve[i] + (d.showPreamp ? d.preamp || 0 : 0)); i ? ctx.lineTo(X, Y) : ctx.moveTo(X, Y); });
      ctx.stroke();
      // nodes
      d.bands.forEach((b, i) => {
        const [X, Y] = this.nodePos(b);
        const sel = i === d.selected;
        ctx.globalAlpha = b.enabled === false ? 0.35 : 1;
        ctx.fillStyle = sel ? col('--accent') : col('--node');
        ctx.beginPath(); ctx.arc(X, Y, sel ? 11 : 9.5, 0, Math.PI * 2); ctx.fill();
        ctx.lineWidth = sel ? 2 : 1.75; ctx.strokeStyle = sel ? col('--surface') : col('--curve'); ctx.stroke();
        ctx.fillStyle = sel ? col('--accent-ink') : col('--node-text'); ctx.font = '600 11px ' + cssFont(); ctx.textAlign = 'center';
        ctx.fillText(String(i + 1), X, Y + 4);
        ctx.globalAlpha = 1;
      });
    }
  }

  hit(e) {
    const r = this.c.getBoundingClientRect(), mx = e.clientX - r.left, my = e.clientY - r.top;
    let best = -1, bd = 22 * 22;
    if (this.data.hideEq) return { i: -1, mx, my };
    this.data.bands.forEach((b, i) => { const [X, Y] = this.nodePos(b); const dd = (X - mx) ** 2 + (Y - my) ** 2; if (dd < bd) { bd = dd; best = i; } });
    return { i: best, mx, my };
  }
  down(e) {
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (this.pointers.size === 2 && this.drag) { // pinch for Q
      const [a, b] = [...this.pointers.values()];
      this.drag.pinch = Math.hypot(a.x - b.x, a.y - b.y); this.drag.q0 = this.data.bands[this.drag.i].q;
      return;
    }
    const { i } = this.hit(e);
    if (i >= 0) {
      this.c.setPointerCapture(e.pointerId);
      this.drag = { i, moved: false };
      this.h.select && this.h.select(i);
    }
  }
  move(e) {
    if (this.pointers.has(e.pointerId)) this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (!this.drag) { this.c.style.cursor = this.hit(e).i >= 0 ? 'grab' : 'crosshair'; return; }
    if (this.drag.pinch && this.pointers.size === 2) {
      const [a, b] = [...this.pointers.values()];
      const dist = Math.hypot(a.x - b.x, a.y - b.y);
      this.h.q && this.h.q(this.drag.i, this.drag.q0 * this.drag.pinch / Math.max(dist, 10), true);
      return;
    }
    const r = this.c.getBoundingClientRect();
    const f = this.fx(e.clientX - r.left), g = this.dy(e.clientY - r.top);
    this.drag.moved = true;
    this.h.drag && this.h.drag(this.drag.i, f, g);
  }
  up(e) {
    this.pointers.delete(e.pointerId);
    if (this.drag && this.pointers.size === 0) { if (this.drag.moved) this.h.dragEnd && this.h.dragEnd(this.drag.i); this.drag = null; }
  }
  dbl(e) {
    const { i, mx, my } = this.hit(e);
    if (i >= 0) this.h.remove && this.h.remove(i);
    else this.h.add && this.h.add(this.fx(mx), this.dy(my));
  }
  wheel(e) {
    const { i } = this.hit(e);
    const sel = i >= 0 ? i : this.data.selected;
    if (sel < 0) return;
    e.preventDefault();
    const b = this.data.bands[sel];
    this.h.q && this.h.q(sel, b.q * Math.pow(1.1, e.deltaY > 0 ? -1 : 1));
  }
}

// Theme colours are light-dark() tokens; getPropertyValue returns them unresolved, so resolve each one
// through a hidden probe element's computed colour.
let probe;
export function cssColor(name) {
  if (!probe) { probe = document.createElement('i'); probe.style.display = 'none'; document.body.append(probe); }
  probe.style.color = `var(${name})`;
  return getComputedStyle(probe).color;
}
const cssFont = () => getComputedStyle(document.body).fontFamily;

export function miniCurve(canvas, bands, shelfForm) {
  const dpr = window.devicePixelRatio || 1, w = canvas.clientWidth || 90, h = canvas.clientHeight || 28;
  canvas.width = w * dpr; canvas.height = h * dpr;
  const ctx = canvas.getContext('2d'); ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const grid = logGrid(90);
  const c = eqCurve(bands, grid, shelfForm);
  const m = Math.max(6, ...c.map(Math.abs));
  ctx.strokeStyle = getComputedStyle(canvas).color; ctx.lineWidth = 1.6;
  ctx.beginPath();
  c.forEach((v, i) => { const X = i / (c.length - 1) * w, Y = h / 2 - v / m * (h / 2 - 2); i ? ctx.lineTo(X, Y) : ctx.moveTo(X, Y); });
  ctx.stroke();
}

export { sampleCurve };
