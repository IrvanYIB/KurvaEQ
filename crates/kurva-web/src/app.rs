//! The one working screen: top bar, profile library, graph, bands, preamp, send bar, and the two sheets.

use crate::actions::{self as act, Field};
use crate::graph::{mini_path, Graph, Overlay, Scene};
use crate::state::*;
use crate::store::{icon_of, quick_starts, TargetKind, PROFILE_ICONS};
use crate::theme::{self, THEMES};
use crate::transport;
use kurva_core::autoeq::{auto_eq, make_target, Options};
use kurva_core::devices::{devices, profile_issues, Device, Family, SlotNames};
use kurva_core::dsp::{auto_preamp, effective_preamp, eq_curve, normalise, sample, Curve};
use kurva_core::model::{FilterType, PreampMode, Profile};
use kurva_core::num::{clamp, r1, to_fixed};
use leptos::html;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

// ---- small helpers -------------------------------------------------------------------------------------------

/// An icon from the inline SVG sprite in index.html.
fn icon(id: &'static str) -> impl IntoView {
    view! { <span class="i" inner_html=format!(r##"<svg aria-hidden="true"><use href="#{id}"/></svg>"##)></span> }
}

fn fmt_g(g: f64) -> String {
    let sign = if g > 0.0 {
        "+"
    } else if g < 0.0 {
        "\u{2212}"
    } else {
        ""
    };
    format!("{sign}{}", to_fixed(g.abs(), 1))
}

// ---- app -----------------------------------------------------------------------------------------------------

pub fn app() -> impl IntoView {
    let s = st();
    // Close menus on any click outside them; keyboard shortcuts.
    let doc = document();
    let close_menus = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
        let inside = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|el| el.closest(".menu-wrap").ok().flatten()).is_some();
        if !inside {
            s.menu.set(Menu::None);
        }
    });
    let _ = doc.add_event_listener_with_callback("click", close_menus.as_ref().unchecked_ref());
    close_menus.forget();
    let keys = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
        let in_field = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|el| el.closest("input, textarea, select, [contenteditable]").ok().flatten()).is_some();
        let dialog = document().query_selector("dialog[open]").ok().flatten().is_some();
        if in_field || dialog {
            return;
        }
        let k = e.key().to_lowercase();
        let ctrl = e.ctrl_key() || e.meta_key();
        if ctrl && k == "z" {
            e.prevent_default();
            undo(if e.shift_key() { 1 } else { -1 });
        } else if ctrl && k == "y" {
            e.prevent_default();
            undo(1);
        } else if (k == "delete" || k == "backspace") && st().lib.with_untracked(|l| l.cur().bands.len()) > st().selected.get_untracked() {
            e.prevent_default();
            act::remove_band(st().selected.get_untracked());
        } else if k == "escape" {
            st().menu.set(Menu::None);
        }
    });
    let _ = doc.add_event_listener_with_callback("keydown", keys.as_ref().unchecked_ref());
    keys.forget();
    // System colour scheme changes recolour the canvas.
    if let Ok(Some(mq)) = window().match_media("(prefers-color-scheme: dark)") {
        let cb = Closure::<dyn FnMut()>::new(move || {
            theme::invalidate();
            st().theme_epoch.update(|x| *x += 1);
        });
        mq.set_onchange(Some(cb.as_ref().unchecked_ref()));
        cb.forget();
    }

    view! {
        {topbar()}
        <div class="shell">
            {library()}
            <div class="scrim only-narrow" hidden=move || !s.lib_open.get() on:click=move |_| s.lib_open.set(false)></div>
            <main class="editor" id="editor">
                {profile_row()}
                {graph_panel()}
                {bands_panel()}
                {sendbar()}
            </main>
        </div>
        {dac_sheet()}
        {text_sheet()}
        {toast_view()}
    }
}

// ---- top bar -------------------------------------------------------------------------------------------------

fn topbar() -> impl IntoView {
    let s = st();
    let status = move || {
        s.conn.with(|c| {
            if s.busy.get() {
                return "Working…".to_string();
            }
            match c.dev {
                Some(d) => {
                    let slot = match (&c.state, d.family) {
                        (Some(st8), Family::Fiio) => format!(" · {}", c.slot_name(st8.slot())),
                        _ => String::new(),
                    };
                    format!("{}{slot}", d.name)
                }
                None => "Connect DAC".into(),
            }
        })
    };
    let dot = move || {
        if s.busy.get() {
            "dot busy"
        } else if s.conn.with(|c| c.dev.is_some()) {
            "dot on"
        } else {
            "dot"
        }
    };
    view! {
        <header class="topbar">
            <button class="icon-btn only-narrow" aria-label="Profiles" on:click=move |_| s.lib_open.set(true)>{icon("i-menu")}</button>
            <div class="brand"><span class="logo" aria-hidden="true"></span>"KurvaEQ"</div>
            <div class="spacer"></div>
            <button class="dac-btn" aria-haspopup="dialog" on:click=move |_| s.dac_open.set(true)>
                <span class=dot></span>
                <span>{status}</span>
            </button>
            {theme_menu()}
        </header>
    }
}

fn theme_icon(id: &str) -> Option<&'static str> {
    match id {
        "system" => Some("i-monitor"),
        "light" => Some("i-sun"),
        "dark" => Some("i-moon"),
        _ => None,
    }
}

fn theme_menu() -> impl IntoView {
    let s = st();
    let open = move || s.menu.get() == Menu::Theme;
    let choose = move |id: &'static str| {
        theme::apply(id);
        s.theme.set(id.to_string());
        s.theme_epoch.update(|x| *x += 1);
        s.menu.set(Menu::None);
    };
    let mut last_group = "";
    let items = THEMES
        .iter()
        .map(|t| {
            let head = (t.group != last_group).then(|| {
                last_group = t.group;
                // A plain divider between theme families (no heading text).
                view! { <div class="menu-sep" role="separator"></div> }
            });
            let id = t.id;
            let lead = match theme_icon(id) {
                Some(i) => icon(i).into_any(),
                None => view! { <span class="swatch" data-swatch=id aria-hidden="true"><i></i><i></i><i></i></span> }.into_any(),
            };
            view! {
                {head}
                <button role="menuitemradio" aria-checked=move || (s.theme.get() == id).to_string() on:click=move |_| choose(id)>
                    {lead}{t.label}
                </button>
            }
        })
        .collect_view();
    let btn_icon = move || {
        let t = s.theme.get();
        let id = theme_icon(&t).unwrap_or("i-palette");
        format!(r##"<svg aria-hidden="true"><use href="#{id}"/></svg>"##)
    };
    view! {
        <div class="menu-wrap">
            <button class="icon-btn" aria-haspopup="menu" aria-expanded=move || open().to_string()
                aria-label=move || format!("Theme: {}", theme::label(&s.theme.get()))
                title=move || format!("Theme: {}", theme::label(&s.theme.get()))
                on:click=move |_| s.menu.set(if open() { Menu::None } else { Menu::Theme })>
                <span class="i" inner_html=btn_icon></span>
            </button>
            <div class="menu theme-menu" role="menu" aria-label="Theme" hidden=move || !open() on:keydown=menu_keys>{items}</div>
        </div>
    }
}

/// Arrow keys move through a menu's items; Escape closes it.
fn menu_keys(e: web_sys::KeyboardEvent) {
    let Some(menu) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
    let Ok(items) = menu.query_selector_all("button") else { return };
    let n = items.length();
    let active = document().active_element();
    let mut i = 0;
    for k in 0..n {
        if items.item(k).map(|x| x.unchecked_into::<web_sys::Element>()) == active {
            i = k;
        }
    }
    let go = |k: u32| {
        if let Some(b) = items.item(k).and_then(|x| x.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = b.focus();
        }
    };
    match e.key().as_str() {
        "ArrowDown" => {
            e.prevent_default();
            go((i + 1) % n);
        }
        "ArrowUp" => {
            e.prevent_default();
            go((i + n - 1) % n);
        }
        "Escape" => st().menu.set(Menu::None),
        _ => {}
    }
}

// ---- library -------------------------------------------------------------------------------------------------

fn lib_item(id: String, archived: bool) -> impl IntoView {
    let s = st();
    let id2 = id.clone();
    // Recomputed only when this profile (or the target DAC) changes.
    let data = Memo::new(move |_| s.lib.with(|l| l.profiles.iter().find(|p| p.id == id2).cloned()));
    let current = {
        let id = id.clone();
        move || s.lib.with(|l| l.current_id.as_deref() == Some(id.as_str()))
    };
    let path = Memo::new(move |_| {
        let form = target_dev().shelf_form;
        data.with(|p| p.as_ref().map(|p| mini_path(&p.bands, form)).unwrap_or_default())
    });
    let on_dac = move || {
        let on = s.lib.with(|l| l.on_dac.clone());
        data.with(|p| p.as_ref().is_some_and(|p| s.conn.with(|c| is_on_dac(p, &on, c))))
    };
    let pick = {
        let id = id.clone();
        move || act::pick_profile(&id)
    };
    let pick2 = pick.clone();
    let restore = {
        let id = id.clone();
        move |e: web_sys::MouseEvent| {
            e.stop_propagation();
            act::restore_archived(&id);
        }
    };
    view! {
        <li>
            <div class="lib-item" role="button" tabindex="0" aria-current=move || current().to_string()
                on:click=move |_| pick()
                on:keydown=move |e: web_sys::KeyboardEvent| if e.key() == "Enter" || e.key() == " " { e.prevent_default(); pick2(); }>
                <span class="pic" inner_html=move || data.with(|p| format!(r##"<svg aria-hidden="true"><use href="#p-{}"/></svg>"##, p.as_ref().map(icon_of).unwrap_or("headphones")))></span>
                <span>
                    <div class="nm">{move || data.with(|p| p.as_ref().map(|p| if p.name.is_empty() { "Untitled".into() } else { p.name.clone() }).unwrap_or_default())}</div>
                    <div class="sub">{move || if on_dac() {
                        view! { <span class="badge">{icon("i-check")}"On DAC"</span> }.into_any()
                    } else {
                        data.with(|p| p.as_ref().map(|p| if p.sub.is_empty() { format!("{} bands", p.active_bands().count()) } else { p.sub.clone() }).unwrap_or_default()).into_any()
                    }}</div>
                </span>
                <svg class="mini" viewBox="0 0 54 22" aria-hidden="true"><path d=move || path.get()></path></svg>
                {archived.then(|| view! { <button class="btn ghost small" on:click=restore.clone()>"Restore"</button> })}
            </div>
        </li>
    }
}

fn library() -> impl IntoView {
    let s = st();
    let ids = move |arch: bool| s.lib.with(|l| l.profiles.iter().filter(|p| p.archived == arch).map(|p| p.id.clone()).collect::<Vec<_>>());
    let import = move |_| {
        s.sheet.set(Sheet::ImportText);
    };
    let restore = move |_| act::pick_file(".json", |_, text| act::restore_backup(&text));
    view! {
        <aside class="library" class:open=move || s.lib_open.get() aria-label="Profiles">
            <div class="lib-head">
                <h2>"Profiles"</h2>
                <button class="icon-btn only-narrow" aria-label="Close profiles" on:click=move |_| s.lib_open.set(false)>{icon("i-x")}</button>
            </div>
            <div class="lib-actions">
                <button class="btn" on:click=move |_| act::new_profile()>{icon("i-plus")}"New"</button>
                <button class="btn" on:click=import>{icon("i-upload")}"Import"</button>
            </div>
            <ul class="lib-list">
                <For each=move || ids(false) key=|id| id.clone() children=move |id| lib_item(id, false) />
            </ul>
            <details class="lib-archive" hidden=move || ids(true).is_empty()>
                <summary>"Archived"</summary>
                <ul class="lib-list">
                    <For each=move || ids(true) key=|id| id.clone() children=move |id| lib_item(id, true) />
                </ul>
            </details>
            <div class="lib-foot">
                <button class="link" on:click=move |_| act::backup()>"Back up library"</button>
                <button class="link" on:click=restore>"Restore"</button>
            </div>
        </aside>
    }
}

// ---- profile row ---------------------------------------------------------------------------------------------

fn profile_row() -> impl IntoView {
    let s = st();
    let open = move || s.menu.get() == Menu::Profile;
    let name = move || s.lib.with(|l| l.cur().name.clone());
    let sub = move || s.lib.with(|l| l.cur().sub.clone());
    let set_name = move |v: String| {
        s.lib.update(|l| l.cur_mut().name = v.chars().take(40).collect());
        save_soon();
    };
    let menu_item = move |label: &'static str, ic: &'static str, danger: bool, f: fn()| {
        view! {
            <button role="menuitem" class:danger=danger on:click=move |_| { s.menu.set(Menu::None); f(); }>{icon(ic)}{label}</button>
        }
    };
    view! {
        <div class="profile-row">
            <button class="icon-btn prof-icon" aria-label="Change icon" on:click=move |_| s.sheet.set(Sheet::Icon)
                inner_html=move || s.lib.with(|l| format!(r##"<svg aria-hidden="true"><use href="#p-{}"/></svg>"##, icon_of(l.cur())))></button>
            <div class="prof-names">
                <input id="profName" class="prof-name" aria-label="Profile name" maxlength="40" spellcheck="false"
                    prop:value=name on:input=move |e| set_name(event_target_value(&e))
                    on:blur=move |e| if event_target_value(&e).trim().is_empty() { set_name("Untitled".into()); }
                    on:keydown=blur_on_enter />
                <input class="prof-sub" aria-label="Notes" maxlength="60" placeholder="Add a note, e.g. the IEM it is for"
                    prop:value=sub on:input=move |e| { let v: String = event_target_value(&e).chars().take(60).collect(); s.lib.update(|l| l.cur_mut().sub = v); save_soon(); }
                    on:keydown=blur_on_enter />
            </div>
            <button class="icon-btn" aria-label="Undo" title="Undo (Ctrl+Z)" disabled=move || !can_undo(-1) on:click=move |_| undo(-1)>{icon("i-undo")}</button>
            <button class="icon-btn" aria-label="Redo" title="Redo (Ctrl+Shift+Z)" disabled=move || !can_undo(1) on:click=move |_| undo(1)>{icon("i-redo")}</button>
            <div class="menu-wrap">
                <button class="icon-btn" aria-haspopup="menu" aria-expanded=move || open().to_string() aria-label="Profile actions"
                    on:click=move |_| s.menu.set(if open() { Menu::None } else { Menu::Profile })>{icon("i-more")}</button>
                <div class="menu right" role="menu" hidden=move || !open() on:keydown=menu_keys>
                    {menu_item("Duplicate", "i-copy", false, act::duplicate)}
                    {menu_item("Copy as APO text", "i-copy", false, || act::copy_text(act::apo_text(), "APO text copied"))}
                    {menu_item("Download APO text", "i-download", false, || {
                        let name: String = st().lib.with_untracked(|l| l.cur().name.clone());
                        let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
                        act::download(&format!("{}.txt", if safe.is_empty() { "profile".into() } else { safe }), &act::apo_text(), "text/plain");
                    })}
                    {menu_item("Archive", "i-archive", false, || act::archive_or_delete(false))}
                    {menu_item("Delete", "i-trash", true, || act::archive_or_delete(true))}
                </div>
            </div>
        </div>
    }
}

fn blur_on_enter(e: web_sys::KeyboardEvent) {
    if e.key() == "Enter" {
        if let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = el.blur();
        }
    }
}

// ---- graph ---------------------------------------------------------------------------------------------------

fn target_points(t: &crate::store::Tune) -> Curve {
    match t.tgt_kind {
        TargetKind::Flat => make_target(0.0, 0.0),
        TargetKind::File if t.tgt.is_some() => t.tgt.clone().unwrap_or_default(),
        _ => make_target(t.bass, t.tilt),
    }
}

#[derive(Default)]
struct Drag {
    i: Option<usize>,
    /// The pointer that grabbed band `i`; only it drags, and lifting it ends the gesture.
    owner: Option<i32>,
    moved: bool,
    pinch: Option<(f64, f64)>,
    pointers: HashMap<i32, (f64, f64)>,
}

thread_local! {
    static GRAPH: RefCell<Option<Rc<Graph>>> = const { RefCell::new(None) };
    static DRAW_PENDING: Cell<bool> = const { Cell::new(false) };
    static DRAG: RefCell<Drag> = RefCell::new(Drag::default());
    static NORM: RefCell<Option<(Curve, Curve)>> = const { RefCell::new(None) };
}

fn graph() -> Option<Rc<Graph>> {
    GRAPH.with(|g| g.borrow().clone())
}

/// Paint on the next animation frame (many changes in one frame paint once).
fn schedule_draw() {
    if DRAW_PENDING.with(|p| p.replace(true)) {
        return;
    }
    let cb = Closure::once_into_js(|| {
        DRAW_PENDING.with(|p| p.set(false));
        draw_now();
    });
    let _ = window().request_animation_frame(cb.unchecked_ref());
}

fn draw_now() {
    let Some(g) = graph() else { return };
    let s = st();
    let d = target_dev_untracked();
    s.lib.with_untracked(|l| {
        let p = l.cur();
        let sel = s.selected.get_untracked();
        let mut overlays = Vec::new();
        NORM.with(|n| {
            if let Some((m, t)) = n.borrow().as_ref() {
                let eq = eq_curve(&p.bands, &g.grid, d.shelf_form);
                let mv: Vec<f64> = g.grid.iter().map(|f| sample(m, *f)).collect();
                let res: Vec<f64> = mv.iter().zip(&eq).map(|(a, b)| a + b).collect();
                overlays.push(Overlay { values: mv, token: "--meas", width: 1.5, dashed: false });
                overlays.push(Overlay { values: g.grid.iter().map(|f| sample(t, *f)).collect(), token: "--target", width: 1.5, dashed: true });
                overlays.push(Overlay { values: res, token: "--result", width: 2.0, dashed: false });
            }
        });
        g.draw(&Scene { bands: &p.bands, selected: (sel < p.bands.len()).then_some(sel), form: d.shelf_form, overlays });
    });
}

fn graph_events(canvas: &web_sys::HtmlCanvasElement) {
    let s = st();
    let bands = move || s.lib.with_untracked(|l| l.cur().bands.clone());
    let pos = |e: &web_sys::PointerEvent| (e.client_x() as f64, e.client_y() as f64);
    let add = |ev: &str, f: Box<dyn FnMut(web_sys::Event)>, passive: bool| {
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let o = web_sys::AddEventListenerOptions::new();
        o.set_passive(passive);
        let _ = canvas.add_event_listener_with_callback_and_add_event_listener_options(ev, cb.as_ref().unchecked_ref(), &o);
        cb.forget();
    };
    let c2 = canvas.clone();
    add(
        "pointerdown",
        Box::new(move |e| {
            let e: web_sys::PointerEvent = e.unchecked_into();
            let Some(g) = graph() else { return };
            let p = pos(&e);
            DRAG.with(|d| {
                let mut d = d.borrow_mut();
                d.pointers.insert(e.pointer_id(), p);
                // Capture every pointer that joins the gesture, so its up/cancel always reaches us.
                let _ = c2.set_pointer_capture(e.pointer_id());
                if d.pointers.len() == 2 {
                    if let Some(i) = d.i {
                        let v: Vec<_> = d.pointers.values().copied().collect();
                        let q0 = bands().get(i).map(|b| b.q).unwrap_or(1.0);
                        d.pinch = Some(((v[0].0 - v[1].0).hypot(v[0].1 - v[1].1), q0));
                        return;
                    }
                }
                let (mx, my) = g.local(p.0, p.1);
                if let Some(i) = g.hit(&bands(), mx, my) {
                    d.i = Some(i);
                    d.owner = Some(e.pointer_id());
                    d.moved = false;
                    drop(d);
                    s.selected.set(i);
                }
            });
        }),
        true,
    );
    let c3 = canvas.clone();
    add(
        "pointermove",
        Box::new(move |e| {
            let e: web_sys::PointerEvent = e.unchecked_into();
            let Some(g) = graph() else { return };
            let p = pos(&e);
            let action = DRAG.with(|d| {
                let mut d = d.borrow_mut();
                let Some(i) = d.i else { return None };
                // Only pointers that are part of the gesture may move the band (a hovering mouse or another
                // finger must not).
                if !d.pointers.contains_key(&e.pointer_id()) {
                    return Some((i, None, None));
                }
                d.pointers.insert(e.pointer_id(), p);
                if let (Some((d0, q0)), 2) = (d.pinch, d.pointers.len()) {
                    let v: Vec<_> = d.pointers.values().copied().collect();
                    let dist = (v[0].0 - v[1].0).hypot(v[0].1 - v[1].1).max(10.0);
                    return Some((i, None, Some(q0 * d0 / dist)));
                }
                if d.owner != Some(e.pointer_id()) {
                    return Some((i, None, None));
                }
                d.moved = true;
                let (mx, my) = g.local(p.0, p.1);
                Some((i, Some((g.fx(mx), g.dy(my))), None))
            });
            match action {
                None => {
                    let (mx, my) = g.local(p.0, p.1);
                    let cur = if g.hit(&bands(), mx, my).is_some() { "grab" } else { "crosshair" };
                    let _ = web_sys::HtmlElement::style(&c3).set_property("cursor", cur);
                }
                Some((i, Some((f, gn)), _)) => act::drag_band(i, f, gn),
                Some((i, None, Some(q))) => act::set_q(i, q),
                _ => {}
            }
        }),
        true,
    );
    let up = move |e: web_sys::Event| {
        let e: web_sys::PointerEvent = e.unchecked_into();
        DRAG.with(|d| {
            let mut d = d.borrow_mut();
            d.pointers.remove(&e.pointer_id());
            // A pinch needs both fingers; the drag ends when the finger that grabbed the band lifts.
            d.pinch = None;
            if d.pointers.is_empty() || d.owner == Some(e.pointer_id()) {
                d.i = None;
                d.owner = None;
            }
        });
    };
    add("pointerup", Box::new(up), true);
    add("pointercancel", Box::new(up), true);
    add("lostpointercapture", Box::new(up), true);
    add(
        "dblclick",
        Box::new(move |e| {
            let e: web_sys::MouseEvent = e.unchecked_into();
            let Some(g) = graph() else { return };
            let (mx, my) = g.local(e.client_x() as f64, e.client_y() as f64);
            match g.hit(&bands(), mx, my) {
                Some(i) => act::remove_band(i),
                None => act::add_band(g.fx(mx), g.dy(my)),
            }
        }),
        true,
    );
    add(
        "wheel",
        Box::new(move |e| {
            let e: web_sys::WheelEvent = e.unchecked_into();
            let Some(g) = graph() else { return };
            let (mx, my) = g.local(e.client_x() as f64, e.client_y() as f64);
            let b = bands();
            let i = g.hit(&b, mx, my).unwrap_or(s.selected.get_untracked());
            let Some(band) = b.get(i) else { return };
            e.prevent_default();
            act::set_q(i, band.q * 1.1f64.powi(if e.delta_y() > 0.0 { -1 } else { 1 }));
        }),
        false,
    );
    let ro = Closure::<dyn FnMut()>::new(schedule_draw);
    if let Ok(obs) = web_sys::ResizeObserver::new(ro.as_ref().unchecked_ref()) {
        obs.observe(canvas);
    }
    ro.forget();
}

fn graph_panel() -> impl IntoView {
    let s = st();
    let canvas_ref = NodeRef::<html::Canvas>::new();
    canvas_ref.on_load(move |c| {
        let c: web_sys::HtmlCanvasElement = c;
        graph_events(&c);
        GRAPH.with(|g| *g.borrow_mut() = Some(Rc::new(Graph::new(c))));
        schedule_draw();
    });
    // Normalised measurement and target, recomputed only when the tune settings change.
    Effect::new(move |_| {
        let n = s.lib.with(|l| l.tune.meas.as_ref().map(|m| (normalise(m), normalise(&target_points(&l.tune)))));
        NORM.with(|x| *x.borrow_mut() = n);
        schedule_draw();
    });
    Effect::new(move |_| {
        s.lib.track();
        s.selected.track();
        s.theme_epoch.track();
        s.conn.track();
        schedule_draw();
    });
    let has_meas = move || s.lib.with(|l| l.tune.meas.is_some());
    let legend = move || {
        let mut items = vec![("EQ curve", "--curve", false)];
        if has_meas() {
            items.extend([("Measurement", "--meas", false), ("Target", "--target", true), ("Measurement + EQ", "--result", false)]);
        }
        items.into_iter().map(|(t, c, dash)| view! { <span class:dash=dash style=format!("--c: var({c})")>{t}</span> }).collect_view()
    };
    view! {
        <section class="panel graph-panel" aria-label="Frequency response">
            <div class="graph-wrap"><canvas node_ref=canvas_ref aria-label="EQ curve. Drag a point to change frequency and gain; scroll or pinch to change Q; double-click to add or remove a band."></canvas></div>
            <div class="graph-foot">
                <div class="legend">{legend}</div>
                <span class="hint only-wide">"Drag a point · scroll for Q · double-click to add or remove"</span>
                <button class="btn ghost small" id="measToggle" aria-expanded=move || s.meas_open.get().to_string() aria-controls="measPanel"
                    on:click=move |_| s.meas_open.update(|x| *x = !*x)>"Measurement & AutoEQ"</button>
            </div>
            <Show when=move || s.meas_open.get()>{meas_panel()}</Show>
        </section>
    }
}

fn meas_panel() -> impl IntoView {
    let s = st();
    let tune = move || s.lib.with(|l| l.tune.clone());
    let set_tune = move |f: Box<dyn FnOnce(&mut crate::store::Tune)>| {
        s.lib.update(|l| f(&mut l.tune));
        save_soon();
    };
    let kind_btn = move |k: TargetKind, label: &'static str| {
        view! { <button role="radio" aria-checked=move || (s.lib.with(|l| l.tune.tgt_kind) == k).to_string()
            on:click=move |_| set_tune(Box::new(move |t| t.tgt_kind = k))>{label}</button> }
    };
    let dev = target_dev;
    let ae_bands = move || s.lib.with(|l| l.ae.bands.unwrap_or(dev().bands)).clamp(1, dev().bands);
    let ae_boost = move || s.lib.with(|l| l.ae.boost).min(dev().gain.1);
    let run_ae = move |_| {
        let (meas, target, ae) = s.lib.with_untracked(|l| (l.tune.meas.clone(), target_points(&l.tune), l.ae.clone()));
        let Some(meas) = meas else { return };
        let d = target_dev_untracked();
        let opt = Options { bands: ae.bands.unwrap_or(d.bands).clamp(1, d.bands), max_boost: ae.boost.min(d.gain.1), shelves: ae.shelves, ..Options::for_device(d) };
        let fit = auto_eq(d, &meas, &target, &opt);
        let name: String = s.lib.with_untracked(|l| l.tune.meas_name.clone()).unwrap_or_else(|| "AutoEQ".into()).chars().take(40).collect();
        let n = fit.bands.len();
        act::add_profile(Profile { name, sub: format!("AutoEQ for {}", d.name), bands: fit.bands, ..Profile::new("") });
        s.ae_info.set(format!("New profile with {n} bands; remaining error ±{} dB RMS.", to_fixed(fit.rms, 2)));
    };
    view! {
        <div class="meas" id="measPanel">
            <div class="meas-col">
                <h3>"Measurement"</h3>
                <p class="muted">{move || tune().meas.map(|m| format!("{} · {} points", tune().meas_name.unwrap_or_else(|| "Measurement".into()), m.len()))
                    .unwrap_or_else(|| "Load a frequency response (CSV or TXT with “frequency, dB” lines) from squig.link, REW or AutoEQ to see your IEM against a target.".into())}</p>
                <div class="row-btns">
                    <button class="btn small" on:click=move |_| act::pick_file(".csv,.txt", |name, text| { let n = name.rsplit_once('.').map(|x| x.0.to_string()).unwrap_or(name); act::load_meas(&text, &n); })>"Load file…"</button>
                    <button class="btn small" on:click=move |_| s.sheet.set(Sheet::PasteMeas)>"Paste"</button>
                    <button class="btn ghost small" hidden=move || tune().meas.is_none() on:click=move |_| set_tune(Box::new(|t| t.meas = None))>"Remove"</button>
                </div>
            </div>
            <div class="meas-col">
                <h3>"Target"</h3>
                <div class="seg small" role="radiogroup" aria-label="Target">
                    {kind_btn(TargetKind::Custom, "Tilt + bass")}{kind_btn(TargetKind::Flat, "Flat")}{kind_btn(TargetKind::File, "File")}
                </div>
                <Show when=move || tune().tgt_kind == TargetKind::Custom>
                    <label class="field"><span>"Bass shelf "<output>{move || fmt_g(tune().bass)}</output>" dB"</span>
                        <input type="range" min="0" max="12" step="0.5" prop:value=move || tune().bass.to_string()
                            on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(0.0); set_tune(Box::new(move |t| t.bass = v)); } /></label>
                    <label class="field"><span>"Tilt "<output>{move || fmt_g(tune().tilt)}</output>" dB/octave"</span>
                        <input type="range" min="-1.5" max="0.5" step="0.1" prop:value=move || tune().tilt.to_string()
                            on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(0.0); set_tune(Box::new(move |t| t.tilt = v)); } /></label>
                </Show>
                <Show when=move || tune().tgt_kind == TargetKind::File>
                    <div class="row-btns">
                        <button class="btn small" on:click=move |_| act::pick_file(".csv,.txt", move |name, text| match kurva_core::codecs::parse_fr(&text) {
                            Ok(pts) => { st().lib.update(|l| { l.tune.tgt = Some(pts); l.tune.tgt_name = Some(name); }); save_soon(); }
                            Err(e) => toast(e),
                        })>"Load target…"</button>
                        <span class="muted">{move || tune().tgt_name.filter(|_| tune().tgt.is_some()).unwrap_or_else(|| "No target file yet".into())}</span>
                    </div>
                </Show>
            </div>
            <div class="meas-col">
                <h3>"AutoEQ"</h3>
                <label class="field"><span>"Bands "<output>{ae_bands}</output></span>
                    <input type="range" min="1" max=move || dev().bands.to_string() step="1" prop:value=move || ae_bands().to_string()
                        on:input=move |e| { let v = event_target_value(&e).parse().ok(); s.lib.update(|l| l.ae.bands = v); save_soon(); } /></label>
                <label class="field"><span>"Max boost "<output>{move || fmt_g(ae_boost())}</output>" dB"</span>
                    <input type="range" min="0" max=move || dev().gain.1.to_string() step="0.5" prop:value=move || ae_boost().to_string()
                        on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(6.0); s.lib.update(|l| l.ae.boost = v); save_soon(); } /></label>
                <label class="check"><input type="checkbox" prop:checked=move || s.lib.with(|l| l.ae.shelves)
                    on:change=move |e| { let v = event_target_checked(&e); s.lib.update(|l| l.ae.shelves = v); save_soon(); } />" Start with a low and a high shelf"</label>
                <button class="btn primary small" disabled=move || tune().meas.is_none() on:click=run_ae>"Create profile from AutoEQ"</button>
                <p class="muted">{move || s.ae_info.get()}</p>
            </div>
        </div>
    }
}

// ---- bands ---------------------------------------------------------------------------------------------------

fn num_cell(i: usize, field: Field, label: &'static str, unit: &'static str, dev: &'static Device, kind: FilterType) -> impl IntoView {
    let s = st();
    let (min, max, step) = match field {
        Field::Freq => (dev.freq.0, dev.freq.1, 1.0),
        Field::Gain => (dev.gain.0, dev.gain.1, 0.1),
        Field::Q => {
            let (a, b) = dev.q_range(kind);
            (a, b, 0.01)
        }
    };
    let disabled = field == Field::Gain && kind.is_pass();
    let value = move || {
        s.hist_ver.track();
        s.lib.with(|l| {
            l.cur()
                .bands
                .get(i)
                .map(|b| match field {
                    Field::Freq => format!("{}", b.freq.round()),
                    Field::Gain if b.kind.is_pass() => String::new(),
                    Field::Gain => to_fixed(b.gain, 1),
                    Field::Q => to_fixed(b.q, 2),
                })
                .unwrap_or_default()
        })
    };
    view! {
        <label class="num">
            <span class="bt-lbl">{label}</span>
            <input type="number" inputmode="decimal" min=min max=max step=step disabled=disabled title=format!("{min} to {max}")
                aria-label=format!("Band {} {label}", i + 1) prop:value=value
                on:focus=move |_| if s.selected.get_untracked() != i { s.selected.set(i); }
                on:change=move |e| act::set_field(i, field, &event_target_value(&e))
                on:keydown=blur_on_enter />
            <span class="unit">{unit}</span>
        </label>
    }
}

fn band_row(i: usize, kind: FilterType, enabled: bool, dev: &'static Device) -> impl IntoView {
    let s = st();
    let types: Vec<FilterType> = FilterType::ALL.into_iter().filter(|t| dev.has_type(*t) || *t == kind).collect();
    let options = types
        .into_iter()
        .map(|t| view! { <option value=t.code() selected=t == kind disabled=!dev.has_type(t)>{t.label()}</option> })
        .collect_view();
    view! {
        <div class="bt-row" class:sel=move || s.selected.get() == i class:off=!enabled role="row">
            <span class="c-i"><button class="idx" aria-label=format!("Select band {}", i + 1) on:click=move |_| s.selected.set(i)>{i + 1}</button></span>
            <span class="c-o"><input type="checkbox" prop:checked=enabled aria-label=format!("Band {} on", i + 1)
                on:change=move |e| { let v = event_target_checked(&e); mutate(None, |p| if let Some(b) = p.bands.get_mut(i) { b.enabled = v; }); } /></span>
            <span class="c-t"><select aria-label=format!("Band {} type", i + 1)
                on:focus=move |_| if s.selected.get_untracked() != i { s.selected.set(i); }
                on:change=move |e| if let Some(t) = FilterType::from_code(&event_target_value(&e)) { act::set_type(i, t); }>{options}</select></span>
            <span class="c-f">
                {num_cell(i, Field::Freq, "Frequency", "Hz", dev, kind)}
                {num_cell(i, Field::Gain, "Gain", "dB", dev, kind)}
                {num_cell(i, Field::Q, "Q", "", dev, kind)}
            </span>
            <span class="c-x"><button class="icon-btn" aria-label=format!("Remove band {}", i + 1) on:click=move |_| act::remove_band(i)>{icon("i-trash")}</button></span>
        </div>
    }
}

fn bands_panel() -> impl IntoView {
    let s = st();
    let rows = move || {
        let d = target_dev();
        s.lib.with(|l| l.cur().bands.iter().enumerate().map(|(i, b)| (i, b.kind, b.enabled, d.id)).collect::<Vec<_>>())
    };
    let count = move || format!("{} of {}", s.lib.with(|l| l.cur().bands.len()), target_dev().bands);
    let empty = move || s.lib.with(|l| l.cur().bands.is_empty());
    view! {
        <section class="panel bands-panel" aria-labelledby="bandsTitle">
            <div class="panel-head">
                <h2 id="bandsTitle">"Bands "<span class="count">{count}</span></h2>
                <button class="btn small" disabled={move || s.lib.with(|l| l.cur().bands.len()) >= target_dev().bands}
                    on:click=move |_| act::add_band(1000.0, 0.0)>{icon("i-plus")}"Add band"</button>
            </div>
            <div class="band-table" role="table" aria-label="Bands">
                <Show when=move || !empty() fallback=move || view! {
                    <div class="empty">
                        <p>"No bands yet. Double-click the graph to place one, add one below, or start from a common shape:"</p>
                        <div class="row-btns">{quick_starts().into_iter().map(|(n, b)| view! {
                            <button class="btn small" on:click=move |_| act::quick_start(n, &b)>{n}</button>
                        }).collect_view()}</div>
                    </div>
                }>
                    <div class="bt-row head" role="row">
                        <span role="columnheader">"#"</span><span role="columnheader" title="On">"On"</span><span role="columnheader">"Type"</span>
                        <span role="columnheader" class="r">"Frequency"</span><span role="columnheader" class="r">"Gain"</span><span role="columnheader" class="r">"Q"</span><span></span>
                    </div>
                    <For each=rows key=|r| *r children=move |(i, k, e, id)| band_row(i, k, e, kurva_core::devices::by_id(id).unwrap()) />
                </Show>
            </div>
            {preamp_row()}
            {notice()}
        </section>
    }
}

fn preamp_row() -> impl IntoView {
    let s = st();
    let auto = move || s.lib.with(|l| l.cur().preamp_mode == PreampMode::Auto);
    let pre = move || {
        let d = target_dev();
        s.lib.with(|l| effective_preamp(l.cur(), d.shelf_form))
    };
    let hint = move || {
        let d = target_dev();
        let p = pre();
        if !d.preamp.writable {
            return format!("{} keeps its own preamp.", d.name);
        }
        let base = if auto() {
            if p < 0.0 {
                "Lowered just enough that the biggest boost cannot clip."
            } else {
                "No boost in this curve, so no headroom is needed."
            }
        } else {
            "Set by hand."
        };
        let whole = (p + 1e-6).floor();
        if d.preamp.whole && whole != p {
            format!("{base} {} uses whole dB, so it gets {} dB.", d.name, fmt_g(whole))
        } else {
            base.to_string()
        }
    };
    let set_mode = move |m: PreampMode| {
        let d = target_dev_untracked();
        mutate(None, |p| {
            if m == PreampMode::Manual && p.preamp_mode != PreampMode::Manual {
                p.preamp = (auto_preamp(&p.bands, d.shelf_form) * 2.0).floor() / 2.0;
            }
            p.preamp_mode = m;
        });
    };
    view! {
        <div class="preamp">
            <span class="pre-label">"Preamp"</span>
            <div class="seg small" role="radiogroup" aria-label="Preamp mode">
                <button role="radio" aria-checked=move || auto().to_string() on:click=move |_| set_mode(PreampMode::Auto)>"Auto"</button>
                <button role="radio" aria-checked=move || (!auto()).to_string() on:click=move |_| set_mode(PreampMode::Manual)>"Manual"</button>
            </div>
            <label class="num"><input type="number" step="0.5" inputmode="decimal" aria-label="Preamp in dB" disabled=auto
                min=move || target_dev().preamp.min.max(-30.0).to_string() max=move || target_dev().preamp.max.max(0.0).to_string()
                prop:value=move || { s.hist_ver.track(); to_fixed(pre(), 1) }
                on:change=move |e| {
                    let v = kurva_core::num::parse_float(&event_target_value(&e));
                    if v.is_finite() {
                        let d = target_dev_untracked();
                        mutate(None, |p| p.preamp = clamp(r1(v), d.preamp.min.max(-30.0), d.preamp.max.max(0.0)));
                    }
                } /><span class="unit">"dB"</span></label>
            <span class="muted pre-hint">{hint}</span>
        </div>
    }
}

fn notice() -> impl IntoView {
    let s = st();
    let issues = move || {
        let d = target_dev();
        s.lib.with(|l| profile_issues(d, l.cur()))
    };
    let note = move || {
        let d = target_dev();
        s.conn.with(|c| c.dev.is_some()).then_some(()).and(d.note).filter(|_| !d.note_android_only || transport::android().is_some())
    };
    move || {
        let iss = issues();
        if !iss.is_empty() {
            let d = target_dev();
            view! {
                <div class="notice" role="status">{icon("i-alert")}<div>
                    <p>{format!("Fix before sending to {}:", d.name)}</p>
                    <ul>{iss.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul>
                </div></div>
            }
            .into_any()
        } else if let Some(n) = note() {
            view! { <div class="notice warn" role="status">{icon("i-alert")}<p>{n}</p></div> }.into_any()
        } else {
            ().into_any()
        }
    }
}

// ---- send bar ------------------------------------------------------------------------------------------------

thread_local! {
    static HOLD: Cell<Option<(i32, f64)>> = const { Cell::new(None) };
}

fn hold_start() {
    let s = st();
    if s.busy.get_untracked() || s.conn.with_untracked(|c| c.dev.is_none()) || HOLD.with(|h| h.get().is_some()) {
        return;
    }
    s.send.update(|u| u.holding = true);
    let t = transport::set_timeout(700, move || {
        HOLD.with(|h| h.set(None));
        st().send.update(|u| u.holding = false);
        act::send_now();
    });
    HOLD.with(|h| h.set(Some((t, js_sys::Date::now()))));
}

fn hold_cancel() {
    if let Some((t, at)) = HOLD.with(|h| h.take()) {
        transport::clear_timeout(t);
        if js_sys::Date::now() - at < 650.0 {
            toast("Keep holding to send. The hold keeps a stray tap from writing to the DAC.");
        }
        st().send.update(|u| u.holding = false);
    }
}

fn sendbar() -> impl IntoView {
    let s = st();
    let on = move || s.lib.with(|l| s.conn.with(|c| is_on_dac(l.cur(), &l.on_dac, c)));
    let target = move || {
        let c = s.conn.get();
        match c.dev {
            None => view! { <span>"Editing for "<b>{target_dev().name}</b>". Connect a DAC to send."</span> }.into_any(),
            Some(d) if d.family == Family::Fiio && d.slots.user.len() > 1 => {
                let active = c.state.as_ref().map(|x| x.slot());
                let opts = d
                    .slots
                    .user
                    .iter()
                    .map(|sl| {
                        let sl = *sl;
                        let (lbl, nm) = (d.slot_label(sl), c.slot_name(sl));
                        let text = format!("{lbl}{}{}", if nm != lbl { format!(" · {nm}") } else { String::new() }, if Some(sl) == active { " (active)" } else { "" });
                        view! { <option value=sl.to_string() selected=c.slot == Some(sl)>{text}</option> }
                    })
                    .collect_view();
                view! {
                    <span>"Send to"</span>
                    <select aria-label="Send to slot" on:change=move |e| { let v = event_target_value(&e).parse().ok(); s.conn.update(|c| c.slot = v); }>{opts}</select>
                    {move || on().then(|| view! { <span class="ok">{icon("i-check")}"On DAC"</span> })}
                }
                .into_any()
            }
            Some(d) => view! {
                <span>"Sends to "<b>{d.name}</b></span>
                {move || on().then(|| view! { <span class="ok">{icon("i-check")}"On DAC"</span> })}
            }
            .into_any(),
        }
    };
    let class = move || {
        let u = s.send.get();
        let mut c = String::from("send-btn");
        if u.progress.is_some() {
            c.push_str(" busy");
        } else if s.conn.with(|c| c.dev.is_none()) {
            c.push_str(" idle");
        } else if on() {
            c.push_str(" done");
        }
        if u.holding {
            c.push_str(" holding");
        }
        c
    };
    let label = move || {
        let u = s.send.get();
        if u.progress.is_some() {
            return (if u.verifying { "Verifying…" } else { "Sending…" }).into_any();
        }
        if s.conn.with(|c| c.dev.is_none()) {
            return view! { {icon("i-usb")}"Connect DAC" }.into_any();
        }
        if on() {
            return view! { {icon("i-check")}"Sent · hold to resend" }.into_any();
        }
        "Hold to send".into_any()
    };
    let fill = move || s.send.with(|u| u.progress.map(|p| format!("{}%", p * 100.0)).unwrap_or_default());
    let connected = move || s.conn.with_untracked(|c| c.dev.is_some());
    view! {
        <div class="sendbar">
            <div class="send-target">{target}</div>
            <button class=class
                on:pointerdown=move |e: web_sys::PointerEvent| {
                    if e.button() != 0 || !connected() { return; }
                    if let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) { let _ = el.set_pointer_capture(e.pointer_id()); }
                    hold_start();
                }
                on:pointerup=move |_| hold_cancel()
                on:pointercancel=move |_| hold_cancel()
                on:pointerleave=move |_| hold_cancel()
                on:keydown=move |e: web_sys::KeyboardEvent| if (e.key() == " " || e.key() == "Enter") && !e.repeat() {
                    e.prevent_default();
                    if connected() { hold_start(); } else { s.dac_open.set(true); }
                }
                on:keyup=move |e: web_sys::KeyboardEvent| if e.key() == " " || e.key() == "Enter" { hold_cancel(); }
                on:blur=move |_| hold_cancel()
                on:click=move |_| if !connected() && !s.busy.get_untracked() { s.dac_open.set(true); }>
                <span class="fill" style:width=fill></span>
                <span class="txt">{label}</span>
            </button>
        </div>
    }
}

// ---- sheets --------------------------------------------------------------------------------------------------

/// A right-hand dialog bound to `open`; closing it (Escape, backdrop, close button) sets `open` to false.
fn sheet(open: Signal<bool>, on_close: impl Fn() + Copy + Send + Sync + 'static, title: impl IntoView + 'static, body: impl IntoView + 'static) -> impl IntoView {
    let r = NodeRef::<html::Dialog>::new();
    Effect::new(move |_| {
        let want = open.get();
        if let Some(d) = r.get() {
            if want && !d.open() {
                let _ = d.show_modal();
            } else if !want && d.open() {
                d.close();
            }
        }
    });
    view! {
        <dialog class="sheet" node_ref=r on:close=move |_| on_close()
            on:click=move |e: web_sys::MouseEvent| {
                let t = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
                if t.as_ref().is_some_and(|t| t.tag_name() == "DIALOG" || t.closest("[data-close]").ok().flatten().is_some()) { on_close(); }
            }>
            <div class="sheet-head"><h2>{title}</h2><button class="icon-btn" data-close aria-label="Close">{icon("i-x")}</button></div>
            <div class="sheet-body">{body}</div>
        </dialog>
    }
}

fn dac_sheet() -> impl IntoView {
    let s = st();
    let body = move || {
        if !s.dac_open.get() {
            return ().into_any();
        }
        match s.conn.with(|c| c.dev) {
            None => dac_disconnected().into_any(),
            Some(d) => dac_connected(d).into_any(),
        }
    };
    let log = move || {
        s.log_ver.track();
        s.dac_open.track(); // log_push skips bumps while the sheet is closed; catch up when it opens
        let t = log_text();
        if t.is_empty() {
            "Nothing yet.".to_string()
        } else {
            t
        }
    };
    let content = view! {
        {body}
        <details class="more"><summary>"HID log"</summary>
            <pre class="log">{log}</pre>
            <div><button class="btn small" on:click=move |_| act::copy_text(log_text(), "Log copied")>{icon("i-copy")}"Copy log"</button></div>
        </details>
        <p class="fine">"Unofficial; not affiliated with CrinEar, FiiO, SnowSky, TRN, TANCHJIM, EPZ or Moondrop. Protocols from the open-source Contour (Apache-2.0) and devicePEQ (0BSD) projects."</p>
    };
    sheet(Signal::derive(move || s.dac_open.get()), move || s.dac_open.set(false), "DAC", content)
}

fn dac_disconnected() -> impl IntoView {
    let s = st();
    let can = transport::hid_available() || transport::android().is_some();
    let opts = devices()
        .iter()
        .map(|d| view! { <option value=d.id selected=move || s.lib.with(|l| l.target_dev().id == d.id)>{d.name}</option> })
        .collect_view();
    let rows = devices()
        .iter()
        .map(|d| {
            view! { <tr><td>{d.name}{d.experimental.then(|| view! { <span class="muted">" (experimental)"</span> })}</td>
                <td class="n">{d.bands}</td><td>{format!("{} to +{} dB", d.gain.0, d.gain.1)}</td></tr> }
        })
        .collect_view();
    view! {
        <div class="sec">
            <h3>"Connect"</h3>
            <p>{if can { "Plug in your DAC, then connect. Nothing is written until you hold Send." } else { "This browser cannot talk to USB devices. Use Chrome or Edge on a computer, or the KurvaEQ Android app." }}</p>
            <div><button class="btn primary" disabled=!can on:click=move |_| act::connect()>{icon("i-usb")}"Connect DAC"</button></div>
        </div>
        <div class="sec">
            <h3>"Editing for"</h3>
            <p class="muted">"Pick your DAC so the editor shows its limits before you connect."</p>
            <select aria-label="DAC" on:change=move |e| { let v = event_target_value(&e); s.lib.update(|l| l.target_dev_id = Some(v)); save_soon(); }>{opts}</select>
            <p class="fine">{move || s.lib.with(|l| l.target_dev().limits_text())}</p>
            <div><button class="btn small" on:click=move |_| act::try_demo()>"Try a demo DAC"</button></div>
        </div>
        <details class="more"><summary>"Supported DACs"</summary>
            <table class="devs"><thead><tr><th>"DAC"</th><th>"Bands"</th><th>"Gain range"</th></tr></thead><tbody>{rows}</tbody></table>
        </details>
    }
}

fn dac_connected(d: &'static Device) -> impl IntoView {
    let s = st();
    let kv = move || {
        let c = s.conn.get();
        let mut rows: Vec<(&str, String)> = vec![("Connection", c.kind.to_string()), ("USB ID", format!("{:04x}:{:04x}", c.vid, c.pid))];
        match &c.state {
            Some(DacState::Wp(w)) => {
                if !w.version.is_empty() {
                    rows.push(("Firmware", w.version.clone()));
                }
                rows.push(("DAC preamp", format!("{} dB", fmt_g(w.preamp as f64))));
            }
            Some(DacState::Fi(f)) => {
                rows.push(("Active slot", c.slot_name(f.slot)));
                if !f.bypass {
                    rows.push(("DAC preamp", format!("{} dB", fmt_g((f.preamp10 as f64 - d.preamp.offset * 10.0) / 10.0))));
                }
            }
            Some(DacState::Gen1) => rows.push(("Read-back", "Not possible in the browser".into())),
            None => {}
        }
        rows.into_iter().map(|(k, v)| view! { <dt>{k}</dt><dd>{v}</dd> }).collect_view()
    };
    view! {
        <div class="devcard">
            <div class="name"><span class="dot on"></span>{d.name}</div>
            <div class="fine">{d.limits_text()}</div>
            <dl class="kv">{kv}</dl>
        </div>
        {import_section(d)}
        <div class="sheet-actions"><button class="btn" on:click=move |_| act::detach(None)>"Disconnect"</button></div>
    }
}

fn import_section(d: &'static Device) -> impl IntoView {
    let s = st();
    let progress = RwSignal::new(None::<f64>);
    let bar = move || {
        progress.get().map(|p| view! { <div class="progress"><i style:width=format!("{}%", (p * 100.0).round())></i></div> })
    };
    if d.family == Family::MoondropGen1 {
        return view! {
            <div class="sec">
                <h3>"Profiles on this DAC"</h3>
                <p>{format!("{} cannot be read in the browser, so its EQ cannot be imported.", d.name)}</p>
            </div>
        }
        .into_any();
    }
    if d.family == Family::WalkPlay {
        return view! {
            <div class="sec">
                <h3>"Profiles on this DAC"</h3>
                <p>{format!("{} holds one EQ. Import it to edit or keep it in your library.", d.name)}</p>
                {bar}
                <div><button class="btn primary" disabled=move || s.busy.get() on:click=move |_| act::import_from_dac(vec![], progress)>{icon("i-download")}"Import current EQ"</button></div>
            </div>
        }
        .into_any();
    }
    let chosen = RwSignal::new(d.slots.user.iter().copied().collect::<BTreeSet<u8>>());
    let rows = d
        .slots
        .user
        .iter()
        .map(|slot| {
            let slot = *slot;
            let lbl = d.slot_label(slot);
            let lbl2 = lbl.clone();
            let name = move || s.conn.with(|c| c.state.as_ref().and_then(|x| x.names()).and_then(|n| n.get(&slot).cloned()).filter(|n| !n.is_empty() && *n != lbl2));
            let active = move || s.conn.with(|c| c.state.as_ref().map(|x| x.slot()) == Some(slot));
            view! {
                <label class="slot-row">
                    <input type="checkbox" prop:checked=move || chosen.with(|c| c.contains(&slot)) aria-label=format!("Import {lbl}")
                        on:change=move |e| { let on = event_target_checked(&e); chosen.update(|c| { if on { c.insert(slot); } else { c.remove(&slot); } }); } />
                    <span class="lbl">{lbl.clone()}</span>
                    {move || match name() { Some(n) => view! { <span class="nm">{n}</span> }.into_any(), None => view! { <span class="nm muted">"No name"</span> }.into_any() }}
                    <span>
                        {move || active().then(|| view! { <span class="act">"Active"</span> })}
                        {(d.slots.names != SlotNames::None).then(|| view! {
                            <button class="btn ghost small" on:click=move |e| { e.prevent_default(); s.sheet.set(Sheet::Rename(slot)); }>"Rename"</button>
                        })}
                    </span>
                </label>
            }
        })
        .collect_view();
    view! {
        <div class="sec">
            <h3>"Profiles on this DAC"</h3>
            <p class="muted">"Reading a slot that is not active switches the DAC to it for a moment, so the sound changes briefly. The active slot is restored afterwards."</p>
            <div class="slot-list">{rows}</div>
            {bar}
            <div><button class="btn primary" disabled=move || s.busy.get()
                on:click=move |_| act::import_from_dac(chosen.get_untracked().into_iter().collect(), progress)>{icon("i-download")}"Import selected"</button></div>
        </div>
    }
    .into_any()
}

fn text_sheet() -> impl IntoView {
    let s = st();
    let title = move || match s.sheet.get() {
        Sheet::ImportText => "Import EQ text".to_string(),
        Sheet::PasteMeas => "Paste a frequency response".into(),
        Sheet::Icon => "Profile icon".into(),
        Sheet::Rename(slot) => format!("Rename {}", s.conn.with(|c| c.dev.map(|d| d.slot_label(slot)).unwrap_or_default())),
        Sheet::None => String::new(),
    };
    let body = move || match s.sheet.get() {
        Sheet::None => ().into_any(),
        Sheet::ImportText => import_body().into_any(),
        Sheet::PasteMeas => paste_body().into_any(),
        Sheet::Icon => icon_body().into_any(),
        Sheet::Rename(slot) => rename_body(slot).into_any(),
    };
    sheet(Signal::derive(move || s.sheet.get() != Sheet::None), move || s.sheet.set(Sheet::None), title, body)
}

fn import_body() -> impl IntoView {
    let s = st();
    let name = RwSignal::new(String::new());
    let text = RwSignal::new(String::new());
    let choose = move |_| {
        act::pick_file(".txt,.json,.csv", move |n, t| {
            text.set(t);
            if name.get_untracked().is_empty() {
                name.set(n.rsplit_once('.').map(|x| x.0.to_string()).unwrap_or(n));
            }
        })
    };
    view! {
        <p class="muted">"Paste Equalizer APO, AutoEQ or squig.link parametric text, or JSON. Two-channel files use the first channel."</p>
        <label class="field"><span>"Name"</span><input type="text" placeholder="Profile name, e.g. the IEM it is for" prop:value=name on:input=move |e| name.set(event_target_value(&e)) /></label>
        <textarea aria-label="EQ text" placeholder="Preamp: -6.2 dB\nFilter 1: ON PK Fc 105 Hz Gain -2.3 dB Q 0.70\n…" prop:value=text on:input=move |e| text.set(event_target_value(&e))></textarea>
        <div><button class="btn small" on:click=choose>{icon("i-upload")}"Choose file…"</button></div>
        <div class="sheet-actions"><button class="btn primary" on:click=move |_| if act::import_text(&name.get_untracked(), &text.get_untracked()) { s.sheet.set(Sheet::None); }>"Import"</button></div>
    }
}

fn paste_body() -> impl IntoView {
    let s = st();
    let text = RwSignal::new(String::new());
    view! {
        <p class="muted">"One “frequency, dB” pair per line. Headers are skipped."</p>
        <textarea aria-label="Frequency response" placeholder="20, 95.1\n21, 95.3\n…" prop:value=text on:input=move |e| text.set(event_target_value(&e))></textarea>
        <div class="sheet-actions"><button class="btn primary" on:click=move |_| if act::load_meas(&text.get_untracked(), "Pasted measurement") { s.sheet.set(Sheet::None); }>"Load"</button></div>
    }
}

fn icon_body() -> impl IntoView {
    let s = st();
    let buttons = PROFILE_ICONS
        .iter()
        .map(|k| {
            let k = *k;
            view! {
                <button aria-label=k aria-pressed=move || s.lib.with(|l| icon_of(l.cur()) == k).to_string()
                    on:click=move |_| { s.lib.update(|l| l.cur_mut().icon = k.into()); save_soon(); s.sheet.set(Sheet::None); }
                    inner_html=format!(r##"<svg aria-hidden="true"><use href="#p-{k}"/></svg>"##)></button>
            }
        })
        .collect_view();
    view! { <div class="icons" role="group" aria-label="Icons">{buttons}</div> }
}

fn rename_body(slot: u8) -> impl IntoView {
    let s = st();
    let len = s.conn.with_untracked(|c| c.dev.map(|d| d.slots.name_length).unwrap_or(8));
    let start = s.conn.with_untracked(|c| c.state.as_ref().and_then(|x| x.names()).and_then(|n| n.get(&slot).cloned()).unwrap_or_default());
    let v = RwSignal::new(start);
    view! {
        <p class="muted">{format!("Up to {len} characters, A–Z and 0–9. The name is saved on the DAC.")}</p>
        <input type="text" maxlength=len aria-label="Slot name" prop:value=v on:input=move |e| v.set(event_target_value(&e)) />
        <div class="sheet-actions"><button class="btn primary" on:click=move |_| act::rename_slot(slot, v.get_untracked())>"Save to DAC"</button></div>
    }
}

fn toast_view() -> impl IntoView {
    let s = st();
    move || {
        s.toast.get().map(|t| {
            let action = t.action.map(|(label, a)| {
                view! { <button on:click=move |_| act::run_toast_action(a.clone())>{label}</button> }
            });
            view! { <div class="toast" role="status"><span>{t.msg}</span>{action}</div> }
        })
    }
}

