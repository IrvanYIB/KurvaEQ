//! The frequency-response graph, drawn on a canvas. Drawing is coalesced to one paint per animation frame, and
//! token colours are resolved once per theme (see `theme::color`).

use crate::theme::{color, font};
use kurva_core::devices::ShelfForm;
use kurva_core::dsp::{band_coefs, eq_curve, log_grid, mag_db, DISPLAY_FS};
use kurva_core::model::Band;
use std::cell::Cell;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d as Ctx, HtmlCanvasElement};

pub const F0: f64 = 20.0;
pub const F1: f64 = 20000.0;
const PAD_L: f64 = 30.0;
const PAD_R: f64 = 10.0;
const PAD_T: f64 = 20.0;
const PAD_B: f64 = 22.0;

pub struct Overlay {
    pub values: Vec<f64>,
    pub token: &'static str,
    pub width: f64,
    pub dashed: bool,
}

pub struct Scene<'a> {
    pub bands: &'a [Band],
    pub selected: Option<usize>,
    pub form: ShelfForm,
    pub overlays: Vec<Overlay>,
}

pub struct Graph {
    pub canvas: HtmlCanvasElement,
    ctx: Ctx,
    pub grid: Vec<f64>,
    range: Cell<(f64, f64)>,
    size: Cell<(f64, f64)>,
}

impl Graph {
    pub fn new(canvas: HtmlCanvasElement) -> Self {
        let ctx: Ctx = canvas.get_context("2d").ok().flatten().unwrap().unchecked_into();
        Graph { canvas, ctx, grid: log_grid(320, F0, F1), range: Cell::new((-12.0, 12.0)), size: Cell::new((0.0, 0.0)) }
    }

    fn measure(&self) -> (f64, f64, f64) {
        let r = self.canvas.get_bounding_client_rect();
        let dpr = web_sys::window().map(|w| w.device_pixel_ratio()).unwrap_or(1.0);
        let (w, h) = (r.width(), r.height());
        let (pw, ph) = ((w * dpr).round() as u32, (h * dpr).round() as u32);
        if self.canvas.width() != pw || self.canvas.height() != ph {
            self.canvas.set_width(pw);
            self.canvas.set_height(ph);
        }
        self.size.set((w, h));
        (w, h, dpr)
    }

    pub fn x(&self, f: f64) -> f64 {
        let w = self.size.get().0;
        PAD_L + (w - PAD_L - PAD_R) * (f / F0).ln() / (F1 / F0).ln()
    }
    pub fn fx(&self, x: f64) -> f64 {
        let w = self.size.get().0;
        F0 * (F1 / F0).powf((x - PAD_L) / (w - PAD_L - PAD_R))
    }
    pub fn y(&self, db: f64) -> f64 {
        let h = self.size.get().1;
        let (a, b) = self.range.get();
        PAD_T + (h - PAD_T - PAD_B) * (b - db) / (b - a)
    }
    pub fn dy(&self, y: f64) -> f64 {
        let h = self.size.get().1;
        let (a, b) = self.range.get();
        b - (y - PAD_T) / (h - PAD_T - PAD_B) * (b - a)
    }

    pub fn node_pos(&self, b: &Band) -> (f64, f64) {
        (self.x(b.freq), self.y(b.eff_gain()))
    }

    /// Nearest band node within 22 px of (mx, my), in canvas CSS pixels.
    pub fn hit(&self, bands: &[Band], mx: f64, my: f64) -> Option<usize> {
        let mut best = None;
        let mut bd = 22.0 * 22.0;
        for (i, b) in bands.iter().enumerate() {
            let (x, y) = self.node_pos(b);
            let d = (x - mx).powi(2) + (y - my).powi(2);
            if d < bd {
                bd = d;
                best = Some(i);
            }
        }
        best
    }

    pub fn local(&self, client_x: f64, client_y: f64) -> (f64, f64) {
        let r = self.canvas.get_bounding_client_rect();
        (client_x - r.left(), client_y - r.top())
    }

    pub fn draw(&self, s: &Scene) {
        let (w, h, dpr) = self.measure();
        if w <= 0.0 {
            return;
        }
        let c = &self.ctx;
        let _ = c.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        c.clear_rect(0.0, 0.0, w, h);
        let curve = eq_curve(s.bands, &self.grid, s.form);
        let (mut lo, mut hi) = (-12.0f64, 12.0f64);
        for v in curve.iter().chain(s.overlays.iter().flat_map(|o| o.values.iter())).filter(|v| v.is_finite()) {
            lo = lo.min(v - 2.0);
            hi = hi.max(v + 2.0);
        }
        self.range.set((((lo / 6.0).floor() * 6.0).max(-40.0), ((hi / 6.0).ceil() * 6.0).min(40.0)));
        let font = font();

        // grid
        c.set_line_width(1.0);
        c.set_stroke_style_str(&color("--grid"));
        c.set_fill_style_str(&color("--muted"));
        c.set_font(&format!("11px {font}"));
        const LINES: [f64; 28] = [
            20., 30., 40., 50., 60., 70., 80., 90., 100., 200., 300., 400., 500., 600., 700., 800., 900., 1000., 2000., 3000., 4000., 5000., 6000., 7000.,
            8000., 9000., 10000., 20000.,
        ];
        for f in LINES {
            let x = self.x(f).round() + 0.5;
            c.set_global_alpha(if f == 100.0 || f == 1000.0 || f == 10000.0 { 0.9 } else { 0.35 });
            c.begin_path();
            c.move_to(x, PAD_T);
            c.line_to(x, h - PAD_B);
            c.stroke();
        }
        c.set_global_alpha(1.0);
        let ticks: &[(f64, &str)] = if w < 520.0 {
            &[(100.0, "100"), (1000.0, "1K"), (10000.0, "10K")]
        } else {
            &[(20.0, "20"), (50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1000.0, "1K"), (2000.0, "2K"), (5000.0, "5K"), (10000.0, "10K"), (20000.0, "20K Hz")]
        };
        for (f, t) in ticks {
            c.set_text_align(if *f == 20.0 {
                "left"
            } else if *f == 20000.0 {
                "right"
            } else {
                "center"
            });
            let _ = c.fill_text(t, self.x(*f), h - 6.0);
        }
        c.set_text_align("right");
        let _ = c.fill_text("dB", PAD_L - 4.0, 11.0);
        let (ra, rb) = self.range.get();
        let step = if rb - ra > 30.0 { 12.0 } else { 6.0 };
        let mut db = ra;
        while db <= rb {
            let y = self.y(db).round() + 0.5;
            c.set_global_alpha(if db == 0.0 { 0.9 } else { 0.35 });
            c.begin_path();
            c.move_to(PAD_L, y);
            c.line_to(w - PAD_R, y);
            c.stroke();
            c.set_global_alpha(1.0);
            let sign = if db > 0.0 {
                "+"
            } else if db < 0.0 {
                "\u{2212}"
            } else {
                ""
            };
            let _ = c.fill_text(&format!("{sign}{}", db.abs()), PAD_L - 4.0, y + 3.0);
            db += step;
        }

        // overlays
        for o in &s.overlays {
            c.set_stroke_style_str(&color(o.token));
            c.set_line_width(o.width);
            let dash = js_sys::Array::new();
            if o.dashed {
                dash.push(&6.into());
                dash.push(&4.into());
            }
            let _ = c.set_line_dash(&dash);
            c.begin_path();
            let mut started = false;
            for (f, v) in self.grid.iter().zip(&o.values) {
                if !v.is_finite() {
                    continue;
                }
                let (x, y) = (self.x(*f), self.y(*v));
                if started {
                    c.line_to(x, y);
                } else {
                    c.move_to(x, y);
                    started = true;
                }
            }
            c.stroke();
            let _ = c.set_line_dash(&js_sys::Array::new());
        }

        // selected band's own response
        if let Some(b) = s.selected.and_then(|i| s.bands.get(i)) {
            let co = band_coefs(b, s.form);
            c.set_fill_style_str(&color("--accent-soft"));
            c.begin_path();
            c.move_to(self.x(F0), self.y(0.0));
            for f in &self.grid {
                c.line_to(self.x(*f), self.y(mag_db(&co, *f, DISPLAY_FS)));
            }
            c.line_to(self.x(F1), self.y(0.0));
            c.close_path();
            c.fill();
        }

        // EQ curve
        c.set_stroke_style_str(&color("--curve"));
        c.set_line_width(2.5);
        c.set_line_join("round");
        c.begin_path();
        for (i, (f, v)) in self.grid.iter().zip(&curve).enumerate() {
            let (x, y) = (self.x(*f), self.y(*v));
            if i == 0 {
                c.move_to(x, y);
            } else {
                c.line_to(x, y);
            }
        }
        c.stroke();

        // nodes
        let node_font = format!("600 11px {font}");
        for (i, b) in s.bands.iter().enumerate() {
            let (x, y) = self.node_pos(b);
            let sel = Some(i) == s.selected;
            c.set_global_alpha(if b.enabled { 1.0 } else { 0.35 });
            c.set_fill_style_str(&color(if sel { "--accent" } else { "--node" }));
            c.begin_path();
            let _ = c.arc(x, y, if sel { 11.0 } else { 9.5 }, 0.0, std::f64::consts::TAU);
            c.fill();
            c.set_line_width(if sel { 2.0 } else { 1.75 });
            c.set_stroke_style_str(&color(if sel { "--surface" } else { "--curve" }));
            c.stroke();
            c.set_fill_style_str(&color(if sel { "--accent-ink" } else { "--node-text" }));
            c.set_font(&node_font);
            c.set_text_align("center");
            let _ = c.fill_text(&(i + 1).to_string(), x, y + 4.0);
            c.set_global_alpha(1.0);
        }
    }
}

/// SVG path (viewBox 0 0 54 22) of a profile's curve for the library list.
pub fn mini_path(bands: &[Band], form: ShelfForm) -> String {
    let grid = log_grid(60, F0, F1);
    let c = eq_curve(bands, &grid, form);
    let m = c.iter().fold(6.0f64, |a, v| a.max(v.abs()));
    let (w, h) = (54.0, 22.0);
    let mut d = String::with_capacity(c.len() * 12);
    for (i, v) in c.iter().enumerate() {
        let x = i as f64 / (c.len() - 1) as f64 * w;
        let y = h / 2.0 - v / m * (h / 2.0 - 2.0);
        d.push_str(&format!("{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" }));
    }
    d
}
