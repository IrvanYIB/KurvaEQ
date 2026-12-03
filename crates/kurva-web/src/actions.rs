//! Things the user does that touch more than one part of the UI: bands, profiles, files, the DAC.

use crate::state::*;
use crate::store::{hash_of, OnDac};
use crate::transport;
use kurva_core::codecs::{parse_eq_text, parse_fr, to_apo};
use kurva_core::devices::{profile_issues, Device, SlotNames};
use kurva_core::dsp::effective_preamp;
use kurva_core::link::Error;
use kurva_core::model::{Band, FilterType, PreampMode, Profile};
use kurva_core::num::{clamp, js_round, parse_float, r1};
use kurva_core::{fiio, walkplay as wp};
use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

// ---- bands ---------------------------------------------------------------------------------------------------

pub fn add_band(f: f64, g: f64) {
    let s = st();
    let d = target_dev_untracked();
    let n = s.lib.with_untracked(|l| l.cur().bands.len());
    if n >= d.bands {
        toast(format!("{} has {} bands; this profile already uses all of them.", d.name, d.bands));
        return;
    }
    mutate(None, |p| p.bands.push(Band::new(FilterType::PK, js_round(clamp(f, d.freq.0, d.freq.1)), r1(clamp(g, d.gain.0, d.gain.1)), 1.0)));
    s.selected.set(n);
}

pub fn remove_band(i: usize) {
    let s = st();
    mutate(None, |p| {
        if i < p.bands.len() {
            p.bands.remove(i);
        }
    });
    let n = s.lib.with_untracked(|l| l.cur().bands.len());
    s.selected.update(|x| *x = (*x).min(n.saturating_sub(1)));
    toast_with(format!("Removed band {}", i + 1), Some(("Undo".into(), ToastAction::Undo)), 4000);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Freq,
    Gain,
    Q,
}

/// A typed value: accepts "1,5" and "2k".
pub fn set_field(i: usize, field: Field, raw: &str) {
    let mut t = raw.trim().replace(',', ".");
    let kilo = t.ends_with(['k', 'K']);
    if kilo {
        t.pop();
    }
    let mut v = parse_float(&t);
    if kilo {
        v *= 1000.0;
    }
    let s = st();
    if !v.is_finite() {
        s.hist_ver.update(|x| *x += 1); // re-render the old value
        s.lib.update(|_| {});
        return;
    }
    let d = target_dev_untracked();
    mutate(None, |p| {
        let Some(b) = p.bands.get_mut(i) else { return };
        match field {
            Field::Freq => b.freq = js_round(clamp(v, d.freq.0, d.freq.1)),
            Field::Gain => b.gain = r1(clamp(v, d.gain.0, d.gain.1)),
            Field::Q => {
                let (a, z) = d.q_range(b.kind);
                b.q = js_round(clamp(v, a, z) * 1000.0) / 1000.0;
            }
        }
    });
}

pub fn set_type(i: usize, kind: FilterType) {
    let d = target_dev_untracked();
    mutate(None, |p| {
        let Some(b) = p.bands.get_mut(i) else { return };
        b.kind = kind;
        let (a, z) = d.q_range(kind);
        b.q = clamp(b.q, a, z);
        if kind.is_pass() {
            b.gain = 0.0;
        }
    });
}

pub fn drag_band(i: usize, f: f64, g: f64) {
    let d = target_dev_untracked();
    mutate(Some(format!("drag{i}")), |p| {
        let Some(b) = p.bands.get_mut(i) else { return };
        b.freq = js_round(clamp(f, d.freq.0, d.freq.1));
        if !b.kind.is_pass() {
            b.gain = r1(clamp(g, d.gain.0, d.gain.1));
        }
    });
}

pub fn set_q(i: usize, q: f64) {
    let d = target_dev_untracked();
    mutate(Some(format!("q{i}")), |p| {
        let Some(b) = p.bands.get_mut(i) else { return };
        let (a, z) = d.q_range(b.kind);
        b.q = js_round(clamp(q, a, z) * 100.0) / 100.0;
    });
}

pub fn quick_start(name: &str, bands: &[Band]) {
    let d = target_dev_untracked();
    let list: Vec<Band> = bands.iter().filter(|b| d.has_type(b.kind)).take(d.bands).cloned().collect();
    mutate(None, |p| p.bands = list);
    toast(format!("Added the {} shape", name.to_lowercase()));
}

// ---- profiles -------------------------------------------------------------------------------------------------

/// An "Undo" toast belongs to the profile it came from; it must not undo an edit on the next one. Every path
/// that changes the current profile calls this first.
fn drop_undo_toast() {
    let s = st();
    if s.toast.with_untracked(|t| t.as_ref().is_some_and(|t| matches!(t.action, Some((_, ToastAction::Undo))))) {
        s.toast.set(None);
    }
}

pub fn pick_profile(id: &str) {
    let s = st();
    drop_undo_toast();
    s.lib.update(|l| l.current_id = Some(id.to_string()));
    s.selected.set(0);
    s.lib_open.set(false);
    save_soon();
}

pub fn add_profile(p: Profile) -> String {
    let s = st();
    drop_undo_toast();
    let mut id = String::new();
    s.lib.update(|l| id = l.add(p));
    s.selected.set(0);
    save_soon();
    id
}

pub fn new_profile() {
    add_profile(Profile::new("New profile"));
    st().lib_open.set(false);
    if let Some(el) = document().get_element_by_id("profName").and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) {
        let _ = el.focus();
        el.select();
    }
}

pub fn duplicate() {
    let s = st();
    drop_undo_toast();
    s.lib.update(|l| {
        let p = l.cur().clone();
        let i = l.profiles.iter().position(|x| x.id == p.id).unwrap_or(0);
        let n = Profile { id: crate::store::uid(), name: format!("{} copy", p.name), archived: false, ..p };
        l.current_id = Some(n.id.clone());
        l.profiles.insert(i, n);
    });
    save_soon();
}

pub fn archive_or_delete(delete: bool) {
    let s = st();
    if s.lib.with_untracked(|l| l.profiles.iter().filter(|p| !p.archived).count()) <= 1 {
        toast("Keep at least one profile. Create another first.");
        return;
    }
    let (p, index) = s.lib.with_untracked(|l| {
        let p = l.cur().clone();
        (p.clone(), l.profiles.iter().position(|x| x.id == p.id).unwrap_or(0))
    });
    drop_undo_toast();
    s.lib.update(|l| {
        if delete {
            l.profiles.remove(index);
        } else {
            l.profiles[index].archived = true;
        }
        l.current_id = l.profiles.iter().find(|x| !x.archived).map(|x| x.id.clone());
    });
    s.selected.set(0);
    save_soon();
    let verb = if delete { "Deleted" } else { "Archived" };
    toast_with(format!("{verb} “{}”", p.name), Some(("Undo".into(), ToastAction::Restore { profile: Box::new(p), index, archived: !delete })), 6000);
}

pub fn run_toast_action(a: ToastAction) {
    let s = st();
    s.toast.set(None);
    match a {
        ToastAction::Undo => undo(-1),
        ToastAction::Restore { profile, index, archived } => {
            let id = profile.id.clone();
            s.lib.update(|l| {
                if archived {
                    if let Some(p) = l.profiles.iter_mut().find(|p| p.id == id) {
                        p.archived = false;
                    }
                } else {
                    let i = index.min(l.profiles.len());
                    l.profiles.insert(i, *profile);
                }
                l.current_id = Some(id);
            });
            save_soon();
        }
    }
}

pub fn restore_archived(id: &str) {
    st().lib.update(|l| {
        if let Some(p) = l.profiles.iter_mut().find(|p| p.id == id) {
            p.archived = false;
        }
    });
    save_soon();
}

pub fn apo_text() -> String {
    let d = target_dev_untracked();
    st().lib.with_untracked(|l| {
        let p = l.cur();
        to_apo(p, effective_preamp(p, d.shelf_form))
    })
}

pub fn import_text(name: &str, text: &str) -> bool {
    match parse_eq_text(text) {
        Ok(mut r) => {
            // Values that are not numbers cannot be saved (JSON has no NaN) and would break the library on reload.
            let before = r.bands.len();
            r.bands.retain(|b| b.freq.is_finite() && b.gain.is_finite() && b.q.is_finite());
            let dropped = before - r.bands.len();
            if !r.preamp.is_finite() {
                r.preamp = 0.0;
            }
            if r.bands.is_empty() {
                toast(if dropped > 0 { "No usable bands: their values are not numbers." } else { "No usable bands found in that text." });
                return false;
            }
            let n = r.bands.len();
            let p = Profile {
                name: if name.trim().is_empty() { "Imported".into() } else { name.trim().chars().take(40).collect() },
                sub: if r.channels > 1 { "Imported (first channel)".into() } else { "Imported".into() },
                bands: r.bands,
                preamp: r.preamp,
                preamp_mode: PreampMode::Auto,
                ..Profile::new("")
            };
            let issues = profile_issues(target_dev_untracked(), &p);
            add_profile(p);
            st().lib_open.set(false);
            let skipped = if dropped > 0 { format!(", skipped {dropped} with values that are not numbers") } else { String::new() };
            toast(format!("Imported {n} bands{skipped}{}", if issues.is_empty() { "" } else { " — check the notes under the bands" }));
            true
        }
        Err(e) => {
            toast(e);
            false
        }
    }
}

pub fn load_meas(text: &str, name: &str) -> bool {
    match parse_fr(text) {
        Ok(pts) => {
            st().lib.update(|l| {
                l.tune.meas = Some(pts);
                l.tune.meas_name = Some(name.to_string());
            });
            save_soon();
            toast("Measurement loaded");
            true
        }
        Err(e) => {
            toast(e);
            false
        }
    }
}

pub fn backup() {
    let json = st().lib.with_untracked(|l| serde_json::json!({ "app": "KurvaEQ", "version": 1, "profiles": l.profiles }).to_string());
    download("kurvaeq-library.json", &json, "application/json");
}

pub fn restore_backup(text: &str) {
    let parsed: Result<Vec<Profile>, String> = serde_json::from_str::<serde_json::Value>(text)
        .map_err(|e| e.to_string())
        .and_then(|j| serde_json::from_value(j.get("profiles").cloned().unwrap_or_default()).map_err(|e| e.to_string()));
    match parsed {
        Ok(ps) => {
            let n = ps.len();
            st().lib.update(|l| {
                for mut p in ps {
                    p.id = crate::store::uid();
                    l.profiles.push(p);
                }
            });
            save_soon();
            toast(format!("Added {n} profiles from the backup"));
        }
        Err(e) => toast(format!("That file is not a KurvaEQ backup: {e}")),
    }
}

// ---- files and clipboard ---------------------------------------------------------------------------------------

pub fn download(name: &str, text: &str, mime: &str) {
    if transport::android_save(name, text) {
        return;
    }
    let parts = js_sys::Array::of1(&JsValue::from_str(text));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts) else { return };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
    let a: web_sys::HtmlAnchorElement = document().create_element("a").unwrap().unchecked_into();
    a.set_href(&url);
    a.set_download(name);
    let _ = document().body().unwrap().append_child(&a);
    a.click();
    transport::set_timeout(1000, move || {
        let _ = web_sys::Url::revoke_object_url(&url);
        a.remove();
    });
}

/// Open the file chooser; `done(name, text)` runs with the chosen file.
pub fn pick_file(accept: &str, done: impl FnOnce(String, String) + 'static) {
    let input: web_sys::HtmlInputElement = document().create_element("input").unwrap().unchecked_into();
    input.set_type("file");
    input.set_accept(accept);
    let el = input.clone();
    let done = std::cell::RefCell::new(Some(done));
    let cb = Closure::<dyn FnMut()>::new(move || {
        let Some(file) = el.files().and_then(|f| f.get(0)) else { return };
        let Some(done) = done.borrow_mut().take() else { return };
        let name = file.name();
        spawn_local(async move {
            if let Ok(t) = wasm_bindgen_futures::JsFuture::from(file.text()).await {
                done(name, t.as_string().unwrap_or_default());
            }
        });
    });
    input.set_onchange(Some(cb.as_ref().unchecked_ref()));
    cb.forget();
    input.click();
}

pub fn copy_text(text: String, ok: &'static str) {
    let nav = window().navigator();
    let clip = js_sys::Reflect::get(&nav, &"clipboard".into()).unwrap_or(JsValue::UNDEFINED);
    let f = js_sys::Reflect::get(&clip, &"writeText".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok());
    let Some(f) = f else {
        toast("Copy was blocked by the browser");
        return;
    };
    let p = f.call1(&clip, &JsValue::from_str(&text)).ok().and_then(|p| p.dyn_into::<js_sys::Promise>().ok());
    spawn_local(async move {
        let done = match p {
            Some(p) => wasm_bindgen_futures::JsFuture::from(p).await.is_ok(),
            None => false,
        };
        toast(if done { ok } else { "Copy was blocked by the browser" });
    });
}

// ---- DAC -------------------------------------------------------------------------------------------------------

/// Run a DAC job with the busy state set; errors become a toast and a log line.
/// Run a DAC job for connection `c`. If the DAC was unplugged (or replaced) meanwhile, the job's outcome and the
/// busy flag belong to the new connection, so they are left alone.
pub async fn with_busy<F: std::future::Future<Output = Result<(), Error>>>(c: &Rc<Conn>, f: F) {
    let s = st();
    s.busy.set(true);
    let r = f.await;
    if !owns(c) {
        return;
    }
    if let Err(e) = r {
        note(&format!("error: {e}"));
        toast_with(e.to_string(), None, 7000);
    }
    s.busy.set(false);
}

pub async fn read_state(c: &Conn) -> Result<DacState, Error> {
    Ok(match &c.session {
        Session::Wp(s) => DacState::Wp(s.read().await?),
        Session::Fi(s) => DacState::Fi(s.read().await?),
        // No read is possible; after a plug-in or a save's restart the cable may be on a firmware preset.
        Session::Gen1(s) => {
            s.select_custom().await?;
            DacState::Gen1
        }
    })
}

pub async fn attach(link: Rc<transport::WebLink>, dev: &'static Device) {
    let s = st();
    let c = Rc::new(Conn { session: new_session(dev, link.clone()), link: link.clone() });
    set_conn(Some(c.clone()));
    s.lib.update(|l| l.target_dev_id = Some(dev.id.into()));
    save_soon();
    s.conn.set(ConnView { dev: Some(dev), kind: link.label, vid: link.vid, pid: link.pid, state: None, slot: None });
    note(&format!("connected {} via {}", dev.name, link.label));
    s.busy.set(true);
    let r = read_state(&c).await;
    // A read that outlived its connection (unplugged, or replaced by another DAC) must not touch the new one.
    if !owns(&c) {
        return;
    }
    match r {
        Ok(state) => {
            let slot = match &state {
                DacState::Fi(f) => Some(if dev.slots.user.contains(&f.slot) { f.slot } else { dev.slots.user[0] }),
                _ => None,
            };
            reconcile_on_dac(dev, &state);
            s.conn.update(|v| {
                v.state = Some(state);
                v.slot = slot;
            });
        }
        Err(e) => {
            note(&format!("error: {e}"));
            toast_with(e.to_string(), None, 7000);
        }
    }
    s.busy.set(false);
}

/// Whether `c` is still the live connection.
fn owns(c: &Rc<Conn>) -> bool {
    conn().is_some_and(|x| Rc::ptr_eq(&x, c))
}

/// The "On DAC" record names a model, not a unit, so check it against what this DAC actually holds and drop it
/// when they differ (e.g. a profile sent to the demo, then a real DAC of the same model plugged in).
fn reconcile_on_dac(dev: &'static Device, state: &DacState) {
    let s = st();
    let Some(on) = s.lib.with_untracked(|l| l.on_dac.clone()) else { return };
    if on.dev_id != dev.id {
        return;
    }
    let p = s.lib.with_untracked(|l| l.profiles.iter().find(|p| p.id == on.profile_id).cloned());
    // Some(true/false) when this read covers the record; None when it cannot be checked.
    let read_hash = p.as_ref().map(hash_of);
    let checked = match (p, state) {
        (None, _) => Some(false),
        (Some(p), DacState::Wp(w)) => Some(wp::plan(dev, &p).is_ok_and(|pl| wp::mismatches(dev, &pl, w).is_empty())),
        (Some(p), DacState::Fi(f)) => match on.slot {
            None => Some(false),
            // Only the active slot was read; a record for another slot cannot be checked, so keep it as it is.
            Some(sl) if sl != f.slot => None,
            Some(sl) => Some(fiio::plan(dev, &p, sl).is_ok_and(|pl| fiio::matches(&pl, f))),
        },
        (Some(_), DacState::Gen1) => None,
    };
    match checked {
        Some(false) => s.lib.update(|l| l.on_dac = None),
        // Record the content this read matched, so undoing an edit later cannot bring back a stale hash.
        Some(true) if on.pending || Some(on.hash) != read_hash => s.lib.update(|l| {
            l.on_dac.iter_mut().for_each(|o| {
                o.pending = false;
                o.hash = read_hash.unwrap_or(o.hash);
            })
        }),
        _ => return,
    }
    save_soon();
}

pub fn detach(msg: Option<&str>) {
    let s = st();
    if let Some(c) = conn() {
        // Unplugged in the middle of a send: the DAC may be partly updated, so its badge cannot be trusted. This
        // runs while the connection is still the current one, so it cannot touch a badge written by a later one.
        let dev_id = c.session_dev().id;
        if s.send.with_untracked(|u| u.progress.is_some()) && s.lib.with_untracked(|l| l.on_dac.as_ref().is_some_and(|o| o.dev_id == dev_id)) {
            s.lib.update(|l| l.on_dac = None);
            save_soon();
        }
        spawn_local(async move { c.link.close().await });
    }
    set_conn(None);
    s.conn.set(ConnView::default());
    s.busy.set(false);
    s.send.set(SendUi::default());
    if let Some(m) = msg {
        toast(m);
    }
}

pub fn connect() {
    spawn_local(async {
        let r = if transport::android().is_some() {
            let list = transport::android_list();
            let Some(first) = list.first() else {
                toast("No supported DAC found on USB. Check the OTG adapter and cable.");
                return;
            };
            transport::android_connect(&first.id, logger(), || detach(Some("DAC unplugged"))).await
        } else {
            transport::hid_request(logger()).await
        };
        match r {
            Ok(Some((link, dev))) => attach(link, dev).await,
            Ok(None) => toast("No DAC was chosen."),
            Err(e) => {
                let m = e.to_string();
                if !m.contains("No device selected") {
                    toast(format!("Could not connect: {m}"));
                }
            }
        }
    });
}

pub fn try_demo() {
    let d = target_dev_untracked();
    spawn_local(async move { attach(transport::demo(d, logger()), d).await });
}

/// Auto-connect a DAC granted earlier, and follow plug / unplug events.
pub fn watch_hid() {
    // The Android app has no WebHID; its plug-in events come through the bridge, so hook those first.
    transport::on_android_attached(|| {
        if conn().is_none() && transport::android().is_some() {
            connect();
        }
    });
    if !transport::hid_available() {
        return;
    }
    transport::hid_watch(|connected, device| {
        if connected {
            if conn().is_none() {
                spawn_local(async {
                    if let Ok(Some((l, d))) = transport::hid_granted(logger()).await {
                        attach(l, d).await;
                    }
                });
            }
        } else if conn().is_some_and(|c| c.link.is_device(&device)) {
            detach(Some("DAC unplugged"));
        }
    });
    spawn_local(async {
        if let Ok(Some((l, d))) = transport::hid_granted(logger()).await {
            attach(l, d).await;
        }
    });
}

pub fn send_now() {
    let s = st();
    let Some(c) = conn() else { return };
    let dev = c.session_dev();
    let p = s.lib.with_untracked(|l| l.cur().clone());
    let issues = profile_issues(dev, &p);
    if let Some(first) = issues.first() {
        toast(format!("Not sent. {first}"));
        return;
    }
    let slot = s.conn.with_untracked(|v| v.slot);
    // The record this send may invalidate; one written later (e.g. by a newer connection) is not ours to drop.
    let badge_before = s.lib.with_untracked(|l| l.on_dac.clone()).filter(|o| o.dev_id == dev.id);
    s.busy.set(true);
    s.send.set(SendUi { holding: false, progress: Some(0.0), verifying: false });
    spawn_local(async move {
        let progress = |a: usize, b: usize, _: &str| {
            if !owns(&c) {
                return; // a late callback from an unplugged DAC must not revive the progress bar
            }
            st().send.set(SendUi { holding: false, progress: Some(a as f64 / b.max(1) as f64), verifying: a + 1 >= b });
        };
        let result: Result<(bool, bool, Vec<String>, Vec<String>, Option<DacState>), Error> = async {
            Ok(match &c.session {
                Session::Wp(w) => {
                    let r = w.write(&p, &progress).await?;
                    (r.ok, false, r.problems, r.warnings, Some(DacState::Wp(r.state)))
                }
                Session::Fi(f) => {
                    let r = f.write(&p, slot, &progress).await?;
                    (r.ok, r.pending, r.problems, r.warnings, r.state.map(DacState::Fi))
                }
                Session::Gen1(g) => {
                    let warnings = g.write(&p, &progress).await?;
                    (true, true, vec![], warnings, Some(DacState::Gen1))
                }
            })
        }
        .await;
        // Unless the DAC confirmed it holds this profile, the badge's old profile may have been partly overwritten.
        // Only the send that still owns the connection may drop it: once the DAC is gone, another connection may
        // have written the badge since, and the next connect of this model re-checks it against the DAC anyway.
        if owns(&c) && !matches!(result, Ok((true, ..))) && badge_before.is_some() && s.lib.with_untracked(|l| l.on_dac == badge_before) {
            s.lib.update(|l| l.on_dac = None);
            save_soon();
        }
        if !owns(&c) {
            return; // unplugged mid-send; the disconnect already reset the UI
        }
        match result {
            Ok((ok, pending, problems, warnings, state)) => {
                if let Some(st8) = state {
                    s.conn.update(|v| v.state = Some(st8));
                }
                if ok {
                    s.lib.update(|l| l.on_dac = Some(OnDac { dev_id: dev.id.into(), profile_id: p.id.clone(), hash: hash_of(&p), slot, pending }));
                    save_soon();
                    // The EQ write is verified; an unplug during the slot rename below must not drop this badge.
                    s.send.set(SendUi::default());
                    if let (Session::Fi(f), Some(sl)) = (&c.session, slot) {
                        if dev.slots.names != SlotNames::None && !pending {
                            let r = f.rename(sl, &p.name).await;
                            if !owns(&c) {
                                return;
                            }
                            match r {
                                Ok(nm) => s.conn.update(|v| {
                                    if let Some(DacState::Fi(st8)) = v.state.as_mut() {
                                        st8.names.insert(sl, nm);
                                    }
                                }),
                                Err(e) => note(&format!("rename: {e}")),
                            }
                        }
                    }
                    let msg = if pending {
                        warnings.last().cloned().unwrap_or_default()
                    } else {
                        format!("Sent and verified. Safe to unplug.{}", warnings.first().map(|w| format!(" {w}")).unwrap_or_default())
                    };
                    toast_with(msg, None, 5000);
                } else {
                    toast_with(format!("Sent, but the read-back did not match ({}). Hold to send again.", problems.join(", ")), None, 7000);
                }
            }
            Err(e) => {
                note(&format!("send error: {e}"));
                toast_with(format!("Send failed: {e}. The DAC may be partly updated; hold to send again."), None, 7000);
            }
        }
        s.busy.set(false);
        s.send.set(SendUi::default());
    });
}

impl Conn {
    pub fn session_dev(&self) -> &'static Device {
        match &self.session {
            Session::Wp(s) => s.dev,
            Session::Fi(s) => s.dev,
            Session::Gen1(s) => s.dev,
        }
    }
}

/// Import the DAC's current EQ (WalkPlay) or the chosen USER slots (FiiO) as profiles.
pub fn import_from_dac(slots: Vec<u8>, progress: RwSignal<Option<f64>>) {
    let s = st();
    let Some(c) = conn() else { return };
    let dev = c.session_dev();
    spawn_local(async move {
        progress.set(Some(0.3));
        with_busy(&c, async {
            match &c.session {
                Session::Wp(w) => {
                    let state = w.read().await?;
                    if !owns(&c) {
                        return Ok(());
                    }
                    progress.set(Some(1.0));
                    let mut p = wp::to_profile(dev, &state);
                    p.name = format!("{} EQ", dev.name);
                    p.sub = format!("Imported from {}", dev.name);
                    let n = p.bands.len();
                    let id = add_profile(p);
                    let p = s.lib.with_untracked(|l| l.cur().clone());
                    s.lib.update(|l| l.on_dac = Some(OnDac { dev_id: dev.id.into(), profile_id: id, hash: hash_of(&p), slot: None, pending: false }));
                    s.conn.update(|v| v.state = Some(DacState::Wp(state)));
                    toast(format!("Imported the DAC's EQ ({n} bands)"));
                }
                Session::Fi(f) => {
                    if slots.is_empty() {
                        toast("Tick at least one slot to import.");
                        return Ok(());
                    }
                    let prog = |a: usize, b: usize, _: &str| {
                        if owns(&c) {
                            progress.set(Some(if b == 0 { 1.0 } else { a as f64 / b as f64 }));
                        }
                    };
                    let got = f.read_slots(&slots, &prog).await?;
                    if !owns(&c) {
                        return Ok(());
                    }
                    let active = s.conn.with_untracked(|v| v.state.as_ref().map(|x| x.slot()));
                    let mut last = None;
                    let count = got.len();
                    for (slot, name, state) in got.into_iter().rev() {
                        // newest first in the library, so add the last slot first
                        let mut p = fiio::to_profile(dev, &state);
                        p.name = if name.is_empty() { dev.slot_label(slot) } else { name };
                        p.sub = format!("{} · {}", dev.name, dev.slot_label(slot));
                        let id = add_profile(p);
                        if Some(slot) == active {
                            let p = s.lib.with_untracked(|l| l.cur().clone());
                            s.lib.update(|l| l.on_dac = Some(OnDac { dev_id: dev.id.into(), profile_id: id.clone(), hash: hash_of(&p), slot: Some(slot), pending: false }));
                            s.conn.update(|v| v.slot = Some(slot));
                        }
                        last = Some(id);
                    }
                    if let Some(id) = last {
                        s.lib.update(|l| l.current_id = Some(id));
                    }
                    save_soon();
                    let back = s.conn.with_untracked(|v| v.state.as_ref().map(|x| v.slot_name(x.slot())).unwrap_or_default());
                    toast_with(format!("Imported {count} profile{} from {}. The DAC is back on {back}.", if count == 1 { "" } else { "s" }, dev.name), None, 6000);
                }
                Session::Gen1(_) => toast(format!("{} cannot be read in the browser.", dev.name)),
            }
            Ok(())
        })
        .await;
        if owns(&c) {
            progress.set(None);
        }
    });
}

pub fn rename_slot(slot: u8, name: String) {
    let s = st();
    let Some(c) = conn() else { return };
    spawn_local(async move {
        let Session::Fi(f) = &c.session else { return };
        let r = f.rename(slot, &name).await;
        if !owns(&c) {
            return;
        }
        match r {
            Ok(n) => {
                s.conn.update(|v| {
                    if let Some(DacState::Fi(st8)) = v.state.as_mut() {
                        st8.names.insert(slot, n);
                    }
                });
                s.sheet.set(Sheet::None);
                toast("Name saved on the DAC");
            }
            Err(e) => toast(e.to_string()),
        }
    });
}
