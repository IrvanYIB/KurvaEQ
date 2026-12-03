//! App state: reactive signals (Send + Sync data only) plus thread-local holders for the browser objects that
//! cannot live in a signal (the DAC connection, timers, undo history).

use crate::store::{hash_of, Lib, OnDac};
use crate::transport::{self, WebLink};
use kurva_core::devices::{Device, Family};
use kurva_core::model::{PreampMode, Profile};
use kurva_core::{fiio, gen1, walkplay as wp};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum DacState {
    Wp(wp::State),
    Fi(fiio::State),
    /// Moondrop gen 1: nothing can be read; the cable was switched to its Custom EQ.
    Gen1,
}

impl DacState {
    pub fn slot(&self) -> u8 {
        match self {
            DacState::Wp(s) => s.slot,
            DacState::Fi(s) => s.slot,
            DacState::Gen1 => 0,
        }
    }
    pub fn names(&self) -> Option<&std::collections::BTreeMap<u8, String>> {
        match self {
            DacState::Fi(s) => Some(&s.names),
            _ => None,
        }
    }
}

/// What the UI shows about the connection.
#[derive(Clone, Debug, Default)]
pub struct ConnView {
    pub dev: Option<&'static Device>,
    pub kind: &'static str,
    pub vid: u16,
    pub pid: u16,
    pub state: Option<DacState>,
    /// FiiO: the USER slot a send goes to.
    pub slot: Option<u8>,
}

impl ConnView {
    pub fn slot_name(&self, s: u8) -> String {
        let Some(d) = self.dev else { return format!("Slot {s}") };
        self.state.as_ref().and_then(|st| st.names()).and_then(|n| n.get(&s)).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| d.slot_label(s))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sheet {
    None,
    ImportText,
    PasteMeas,
    Icon,
    Rename(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    None,
    Theme,
    Profile,
}

#[derive(Clone, Debug)]
pub enum ToastAction {
    Undo,
    Restore { profile: Box<Profile>, index: usize, archived: bool },
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u32,
    pub msg: String,
    pub action: Option<(String, ToastAction)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SendUi {
    pub holding: bool,
    /// Some(fraction) while sending.
    pub progress: Option<f64>,
    pub verifying: bool,
}

#[derive(Clone, Copy)]
pub struct St {
    pub lib: RwSignal<Lib>,
    pub selected: RwSignal<usize>,
    pub hist_ver: RwSignal<u32>,
    pub conn: RwSignal<ConnView>,
    pub busy: RwSignal<bool>,
    pub toast: RwSignal<Option<Toast>>,
    pub sheet: RwSignal<Sheet>,
    pub dac_open: RwSignal<bool>,
    pub lib_open: RwSignal<bool>,
    pub menu: RwSignal<Menu>,
    pub theme: RwSignal<String>,
    pub theme_epoch: RwSignal<u32>,
    pub meas_open: RwSignal<bool>,
    pub send: RwSignal<SendUi>,
    pub log_ver: RwSignal<u32>,
    pub ae_info: RwSignal<String>,
}

thread_local! {
    static ST: Cell<Option<St>> = const { Cell::new(None) };
    static CONN: RefCell<Option<Rc<Conn>>> = const { RefCell::new(None) };
    static HIST: RefCell<HashMap<String, (Vec<Snap>, Vec<Snap>)>> = RefCell::new(HashMap::new());
    static LAST_KEY: RefCell<(Option<String>, f64)> = const { RefCell::new((None, 0.0)) };
    static SAVE_TIMER: Cell<Option<i32>> = const { Cell::new(None) };
    static TOAST_TIMER: Cell<Option<i32>> = const { Cell::new(None) };
    static LOG: RefCell<VecDeque<String>> = RefCell::new(VecDeque::new());
}

pub fn st() -> St {
    ST.with(|s| s.get()).expect("state")
}

pub fn init() -> St {
    let s = St {
        lib: RwSignal::new(Lib::load()),
        selected: RwSignal::new(0),
        hist_ver: RwSignal::new(0),
        conn: RwSignal::new(ConnView::default()),
        busy: RwSignal::new(false),
        toast: RwSignal::new(None),
        sheet: RwSignal::new(Sheet::None),
        dac_open: RwSignal::new(false),
        lib_open: RwSignal::new(false),
        menu: RwSignal::new(Menu::None),
        theme: RwSignal::new(crate::theme::current()),
        theme_epoch: RwSignal::new(0),
        meas_open: RwSignal::new(false),
        send: RwSignal::new(SendUi::default()),
        log_ver: RwSignal::new(0),
        ae_info: RwSignal::new(String::new()),
    };
    ST.with(|x| x.set(Some(s)));
    s
}

// ---- connection -------------------------------------------------------------------------------------------

pub enum Session {
    Wp(wp::Session<Rc<WebLink>>),
    Fi(fiio::Session<Rc<WebLink>>),
    Gen1(gen1::Session<Rc<WebLink>>),
}

pub struct Conn {
    pub link: Rc<WebLink>,
    pub session: Session,
}

pub fn conn() -> Option<Rc<Conn>> {
    CONN.with(|c| c.borrow().clone())
}

pub fn set_conn(c: Option<Rc<Conn>>) {
    CONN.with(|x| *x.borrow_mut() = c);
}

pub fn new_session(dev: &'static Device, link: Rc<WebLink>) -> Session {
    match dev.family {
        Family::WalkPlay => Session::Wp(wp::Session::new(dev, link)),
        Family::Fiio => Session::Fi(fiio::Session::new(dev, link)),
        Family::MoondropGen1 => Session::Gen1(gen1::Session::new(dev, link)),
    }
}

// ---- library edits, undo, saving ---------------------------------------------------------------------------

#[derive(Clone)]
struct Snap {
    bands: Vec<kurva_core::Band>,
    preamp: f64,
    mode: PreampMode,
}

fn snap(p: &Profile) -> Snap {
    Snap { bands: p.bands.clone(), preamp: p.preamp, mode: p.preamp_mode }
}

/// Save the library 150 ms after the last change.
pub fn save_soon() {
    SAVE_TIMER.with(|t| {
        if let Some(id) = t.take() {
            transport::clear_timeout(id);
        }
        t.set(Some(transport::set_timeout(150, || {
            SAVE_TIMER.with(|t| t.set(None));
            st().lib.with_untracked(|l| l.save());
        })));
    });
}

/// Change the current profile's bands or preamp with an undo step. Edits with the same `key` within 0.9 s
/// (a drag, a wheel turn) share one step.
pub fn mutate(key: Option<String>, f: impl FnOnce(&mut Profile)) {
    let s = st();
    let now = js_sys::Date::now();
    let merge = LAST_KEY.with(|k| {
        let k = k.borrow();
        key.is_some() && k.0 == key && now - k.1 < 900.0
    });
    let id = s.lib.with_untracked(|l| l.cur().id.clone());
    if !merge {
        let sn = s.lib.with_untracked(|l| snap(l.cur()));
        HIST.with(|h| {
            let mut h = h.borrow_mut();
            let e = h.entry(id).or_default();
            e.0.push(sn);
            if e.0.len() > 100 {
                e.0.remove(0);
            }
            e.1.clear();
        });
    }
    LAST_KEY.with(|k| *k.borrow_mut() = (key, now));
    s.lib.update(|l| f(l.cur_mut()));
    s.hist_ver.update(|v| *v += 1);
    save_soon();
}

/// Undo (dir < 0) or redo (dir > 0) on the current profile.
pub fn undo(dir: i32) {
    let s = st();
    let id = s.lib.with_untracked(|l| l.cur().id.clone());
    let cur = s.lib.with_untracked(|l| snap(l.cur()));
    let restored = HIST.with(|h| {
        let mut h = h.borrow_mut();
        let e = h.get_mut(&id)?;
        let (from, to) = if dir < 0 { (&mut e.0, &mut e.1) } else { (&mut e.1, &mut e.0) };
        let sn = from.pop()?;
        to.push(cur);
        Some(sn)
    });
    let Some(sn) = restored else { return };
    LAST_KEY.with(|k| *k.borrow_mut() = (None, 0.0));
    s.lib.update(|l| {
        let p = l.cur_mut();
        p.bands = sn.bands;
        p.preamp = sn.preamp;
        p.preamp_mode = sn.mode;
    });
    let n = s.lib.with_untracked(|l| l.cur().bands.len());
    s.selected.update(|x| *x = (*x).min(n.saturating_sub(1)));
    s.hist_ver.update(|v| *v += 1);
    save_soon();
}

pub fn can_undo(dir: i32) -> bool {
    let s = st();
    s.hist_ver.track();
    let id = s.lib.with(|l| l.cur().id.clone());
    HIST.with(|h| h.borrow().get(&id).is_some_and(|e| if dir < 0 { !e.0.is_empty() } else { !e.1.is_empty() }))
}

// ---- toast ------------------------------------------------------------------------------------------------

pub fn toast(msg: impl Into<String>) {
    toast_with(msg, None, 4000);
}

pub fn toast_with(msg: impl Into<String>, action: Option<(String, ToastAction)>, ms: u32) {
    let s = st();
    let id = js_sys::Date::now() as u32;
    s.toast.set(Some(Toast { id, msg: msg.into(), action }));
    TOAST_TIMER.with(|t| {
        if let Some(x) = t.take() {
            transport::clear_timeout(x);
        }
        t.set(Some(transport::set_timeout(ms, move || {
            if st().toast.with_untracked(|t| t.as_ref().map(|t| t.id)) == Some(id) {
                st().toast.set(None);
            }
        })));
    });
}

// ---- HID log ------------------------------------------------------------------------------------------------

fn stamp() -> String {
    let d = js_sys::Date::new_0();
    format!("{:02}:{:02}:{:02}.{:03}", d.get_hours(), d.get_minutes(), d.get_seconds(), d.get_milliseconds())
}

pub fn log_push(line: String) {
    LOG.with(|l| {
        let mut l = l.borrow_mut();
        l.push_back(format!("{} {line}", stamp()));
        while l.len() > 400 {
            l.pop_front();
        }
    });
    // Only the open DAC sheet shows the log; skip the re-render otherwise.
    if st().dac_open.get_untracked() {
        st().log_ver.update(|v| *v += 1);
    }
}

pub fn note(msg: &str) {
    log_push(format!("-- {msg}"));
}

pub fn log_text() -> String {
    LOG.with(|l| l.borrow().iter().cloned().collect::<Vec<_>>().join("\n"))
}

pub fn logger() -> transport::Logger {
    Rc::new(|dir: &str, id: u8, d: &[u8]| log_push(transport::log_line(dir, id, d)))
}

// ---- derived ---------------------------------------------------------------------------------------------------

/// The DAC the editor shows limits for: the connected one, else the one picked in the DAC sheet.
pub fn target_dev() -> &'static Device {
    let s = st();
    s.conn.with(|c| c.dev).unwrap_or_else(|| s.lib.with(|l| l.target_dev()))
}

pub fn target_dev_untracked() -> &'static Device {
    let s = st();
    s.conn.with_untracked(|c| c.dev).unwrap_or_else(|| s.lib.with_untracked(|l| l.target_dev()))
}

/// The record names a model, not a unit, so it only counts once this connection has read the DAC (which is when
/// `reconcile_on_dac` checks it). A FiiO read covers only the active slot, so a record for another slot stays hidden.
pub fn is_on_dac(p: &Profile, on: &Option<OnDac>, c: &ConnView) -> bool {
    let (Some(on), Some(d), Some(state)) = (on, c.dev, c.state.as_ref()) else { return false };
    !on.pending
        && on.dev_id == d.id
        && on.profile_id == p.id
        && on.hash == hash_of(p)
        && (d.family != Family::Fiio || (on.slot == c.slot && on.slot == Some(state.slot())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fiio_view(state_slot: Option<u8>, pick: u8) -> ConnView {
        let dev = kurva_core::devices::devices().iter().find(|d| d.family == Family::Fiio).unwrap();
        ConnView {
            dev: Some(dev),
            state: state_slot.map(|slot| {
                DacState::Fi(fiio::State { slot, count: 0, preamp10: 0, bands: vec![], bypass: false, names: Default::default() })
            }),
            slot: Some(pick),
            ..Default::default()
        }
    }

    #[test]
    fn on_dac_badge_needs_a_read_of_that_slot_on_this_connection() {
        let p = Profile::new("p");
        let v = fiio_view(Some(3), 3);
        let on = Some(OnDac { dev_id: v.dev.unwrap().id.into(), profile_id: p.id.clone(), hash: hash_of(&p), slot: Some(3), pending: false });
        assert!(is_on_dac(&p, &on, &v), "read and verified on this connection");
        assert!(!is_on_dac(&p, &on, &fiio_view(None, 3)), "the read failed, so nothing was checked");
        let mut other = on.clone();
        other.as_mut().unwrap().slot = Some(4);
        assert!(!is_on_dac(&p, &other, &fiio_view(Some(3), 4)), "slot 4 was never read on this connection");
        let mut sent = on.clone();
        sent.as_mut().unwrap().pending = true;
        assert!(!is_on_dac(&p, &sent, &v), "a JA11 send is not verified until the DAC is read again");
    }
}
