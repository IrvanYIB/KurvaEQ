//! Transports: WebHID (desktop Chrome/Edge), the Android USB-host bridge (`window.ContourAndroid`) and the demo
//! simulator. All three feed one [`WebLink`], which matches replies to requests for the protocol sessions.
//!
//! WebHID and the Android bridge are reached through `js_sys::Reflect`, so no unstable web-sys bindings are needed.

use js_sys::{Array, Function, Promise, Reflect, Uint8Array};
use kurva_core::devices::{self, Device};
use kurva_core::hid::{from_hex, output_sizes, spaced_hex, to_hex};
use kurva_core::link::{Error, Link, Matcher, Result};
use kurva_core::sim::Sim;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

pub fn now() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}

pub fn set_timeout(ms: u32, f: impl FnOnce() + 'static) -> i32 {
    let cb = Closure::once_into_js(f);
    web_sys::window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms as i32).unwrap_or(0)
}

pub fn clear_timeout(id: i32) {
    web_sys::window().unwrap().clear_timeout_with_handle(id);
}

pub async fn sleep(ms: u32) {
    let p = Promise::new(&mut |res, _| {
        let _ = web_sys::window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms as i32);
    });
    let _ = JsFuture::from(p).await;
}

fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &JsValue::from_str(k)).unwrap_or(JsValue::UNDEFINED)
}

fn call(o: &JsValue, method: &str, args: &[JsValue]) -> std::result::Result<JsValue, JsValue> {
    let f: Function = get(o, method).dyn_into()?;
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    f.apply(o, &a)
}

fn js_err(e: JsValue) -> Error {
    let msg = get(&e, "message").as_string().or_else(|| e.as_string()).unwrap_or_else(|| "unknown error".into());
    Error::Msg(msg)
}

pub enum Kind {
    Hid(JsValue),
    Android,
    Demo(RefCell<Sim>),
}

struct Waiter {
    id: u32,
    matcher: Matcher,
    tx: futures_channel::oneshot::Sender<Vec<u8>>,
}

/// Logger for the HID log: ("TX" | "RX" | "--", report ID, data).
pub type Logger = Rc<dyn Fn(&str, u8, &[u8])>;

pub struct WebLink {
    pub kind: Kind,
    pub label: &'static str,
    pub vid: u16,
    pub pid: u16,
    sizes: BTreeMap<u8, usize>,
    fallback_size: usize,
    waiters: Rc<RefCell<Vec<Waiter>>>,
    next: Cell<u32>,
    last_input: Cell<f64>,
    log: Logger,
    me: RefCell<Weak<WebLink>>,
    _listener: RefCell<Option<Closure<dyn FnMut(JsValue)>>>,
}

impl WebLink {
    fn new(kind: Kind, label: &'static str, vid: u16, pid: u16, sizes: BTreeMap<u8, usize>, fallback: usize, log: Logger) -> Rc<Self> {
        let l = Rc::new(WebLink {
            kind,
            label,
            vid,
            pid,
            sizes,
            fallback_size: fallback,
            waiters: Rc::new(RefCell::new(Vec::new())),
            next: Cell::new(0),
            last_input: Cell::new(0.0),
            log,
            me: RefCell::new(Weak::new()),
            _listener: RefCell::new(None),
        });
        *l.me.borrow_mut() = Rc::downgrade(&l);
        l
    }

    /// An input report arrived (report ID stripped).
    pub fn input(&self, id: u8, d: Vec<u8>) {
        (self.log)("RX", id, &d);
        self.last_input.set(now());
        let mut ws = self.waiters.borrow_mut();
        if let Some(pos) = ws.iter().position(|w| (w.matcher)(id, &d)) {
            let w = ws.remove(pos);
            let _ = w.tx.send(d);
        }
    }

    fn pad(&self, id: u8, data: &[u8]) -> Vec<u8> {
        let n = self.sizes.get(&id).copied().filter(|n| *n > 0).unwrap_or(self.fallback_size);
        let mut d = data.to_vec();
        if n > d.len() {
            d.resize(n, 0);
        }
        d
    }

    pub fn is_device(&self, dev: &JsValue) -> bool {
        matches!(&self.kind, Kind::Hid(h) if h == dev)
    }

    pub async fn close(&self) {
        match &self.kind {
            Kind::Hid(h) => {
                if let Some(l) = self._listener.borrow_mut().take() {
                    let _ = call(h, "removeEventListener", &["inputreport".into(), l.as_ref().clone()]);
                }
                if let Ok(p) = call(h, "close", &[]) {
                    if let Ok(p) = p.dyn_into::<Promise>() {
                        let _ = JsFuture::from(p).await;
                    }
                }
            }
            Kind::Android => {
                if let Some(a) = android() {
                    let _ = call(&a, "setAudioStream", &[false.into()]);
                    let _ = call(&a, "close", &[]);
                }
            }
            Kind::Demo(_) => {}
        }
    }
}

impl Link for WebLink {
    async fn send(&self, id: u8, data: &[u8]) -> Result<()> {
        let d = self.pad(id, data);
        (self.log)("TX", id, &d);
        match &self.kind {
            Kind::Hid(h) => {
                let p = call(h, "sendReport", &[id.into(), Uint8Array::from(&d[..]).into()]).map_err(js_err)?;
                JsFuture::from(p.dyn_into::<Promise>().map_err(js_err)?).await.map_err(js_err)?;
            }
            Kind::Android => {
                let a = android().ok_or(Error::Msg("The Android bridge is gone.".into()))?;
                let r = call(&a, "send", &[id.into(), to_hex(&d).into()]).map_err(js_err)?;
                if let Some(e) = r.as_string().filter(|s| !s.is_empty()) {
                    return Err(Error::Msg(e));
                }
            }
            Kind::Demo(sim) => {
                let replies = sim.borrow_mut().handle(id, &d);
                let me = self.me.borrow().clone();
                for (rid, r) in replies {
                    let me = me.clone();
                    set_timeout(4 + (js_sys::Math::random() * 6.0) as u32, move || {
                        if let Some(l) = me.upgrade() {
                            l.input(rid, r);
                        }
                    });
                }
            }
        }
        Ok(())
    }

    async fn request(&self, id: u8, data: &[u8], matcher: Matcher, timeout_ms: u32) -> Result<Vec<u8>> {
        let (tx, rx) = futures_channel::oneshot::channel();
        let wid = self.next.get();
        self.next.set(wid.wrapping_add(1));
        self.waiters.borrow_mut().push(Waiter { id: wid, matcher, tx });
        let ws = Rc::downgrade(&self.waiters);
        // Dropping the sender ends the wait with an error: that is the timeout.
        let timer = set_timeout(timeout_ms, move || {
            if let Some(ws) = ws.upgrade() {
                ws.borrow_mut().retain(|w| w.id != wid);
            }
        });
        if let Err(e) = self.send(id, data).await {
            self.waiters.borrow_mut().retain(|w| w.id != wid);
            clear_timeout(timer);
            return Err(e);
        }
        match rx.await {
            Ok(d) => {
                clear_timeout(timer);
                Ok(d)
            }
            Err(_) => Err(Error::Timeout),
        }
    }

    async fn sleep(&self, ms: u32) {
        sleep(ms).await
    }

    async fn drain(&self, _id: u8, quiet_ms: u32) {
        let end = now() + 1000.0;
        while now() < end {
            if now() - self.last_input.get() >= quiet_ms as f64 {
                return;
            }
            sleep(quiet_ms).await;
        }
    }
}

// ---- WebHID ---------------------------------------------------------------------------------------------

fn hid() -> Option<JsValue> {
    let n = web_sys::window()?.navigator();
    let h = get(&n, "hid");
    (!h.is_undefined() && !h.is_null()).then_some(h)
}

pub fn hid_available() -> bool {
    hid().is_some()
}

/// Why this browser cannot reach a DAC, worded for the platform it runs on (shown when WebHID is missing).
pub fn no_usb_reason() -> &'static str {
    let ua = web_sys::window().and_then(|w| w.navigator().user_agent().ok()).unwrap_or_default();
    let secure = web_sys::window().map(|w| w.is_secure_context()).unwrap_or(true);
    if !secure {
        "USB access needs a secure page. Open https://kurvaeq.vercel.app instead of this address."
    } else if ua.contains("iPhone") || ua.contains("iPad") || (ua.contains("Macintosh") && ua.contains("Mobile/")) {
        "iPhone and iPad browsers cannot talk to USB DACs. Use Chrome or Edge on a computer."
    } else if ua.contains("Android") {
        "This phone's browser cannot talk to USB DACs. WebHID on Android requires Chrome 158 or later and Android 17 \
         (API 37) or later. Otherwise use Chrome or Edge on a computer. You can still edit profiles here and send them later."
    } else if ua.contains("Firefox/") || (ua.contains("Safari/") && !ua.contains("Chrome/") && !ua.contains("Chromium/")) {
        "This browser cannot talk to USB DACs. Use Chrome or Edge on a computer."
    } else {
        "This browser cannot talk to USB DACs. Use an up-to-date Chrome or Edge on a computer."
    }
}

fn hid_ids(h: &JsValue) -> (u16, u16, String) {
    (get(h, "vendorId").as_f64().unwrap_or(0.0) as u16, get(h, "productId").as_f64().unwrap_or(0.0) as u16, get(h, "productName").as_string().unwrap_or_default())
}

fn hid_output_sizes(h: &JsValue) -> BTreeMap<u8, usize> {
    let mut sizes = BTreeMap::new();
    for c in Array::from(&get(h, "collections")).iter() {
        for r in Array::from(&get(&c, "outputReports")).iter() {
            let id = get(&r, "reportId").as_f64().unwrap_or(0.0) as u8;
            let bits: f64 = Array::from(&get(&r, "items")).iter().map(|it| get(&it, "reportSize").as_f64().unwrap_or(0.0) * get(&it, "reportCount").as_f64().unwrap_or(0.0)).sum();
            sizes.insert(id, (bits / 8.0) as usize);
        }
    }
    sizes
}

/// The HIDDevice (one per HID interface) that carries the protocol's report.
fn pick(list: &[JsValue]) -> Option<(JsValue, &'static Device)> {
    let found = |h: &JsValue| {
        let (v, p, n) = hid_ids(h);
        devices::find(v, p, Some(&n))
    };
    for h in list {
        if let Some(d) = found(h) {
            if hid_output_sizes(h).contains_key(&d.report_id) {
                return Some((h.clone(), d));
            }
        }
    }
    list.iter().find_map(|h| found(h).map(|d| (h.clone(), d)))
}

async fn granted_list() -> Vec<JsValue> {
    let Some(h) = hid() else { return vec![] };
    let Ok(p) = call(&h, "getDevices", &[]) else { return vec![] };
    let Ok(p) = p.dyn_into::<Promise>() else { return vec![] };
    JsFuture::from(p).await.map(|v| Array::from(&v).to_vec()).unwrap_or_default()
}

async fn open_hid(list: Vec<JsValue>, log: Logger) -> Result<Option<(Rc<WebLink>, &'static Device)>> {
    // requestDevice returns only the chosen interface; add siblings already granted for the same device.
    let mut all = list.clone();
    for g in granted_list().await {
        let (gv, gp, _) = hid_ids(&g);
        if list.iter().any(|l| hid_ids(l).0 == gv && hid_ids(l).1 == gp) && !all.contains(&g) {
            all.push(g);
        }
    }
    let Some((h, dev)) = pick(&all) else { return Ok(None) };
    if !get(&h, "opened").as_bool().unwrap_or(false) {
        let p = call(&h, "open", &[]).map_err(js_err)?;
        JsFuture::from(p.dyn_into::<Promise>().map_err(js_err)?).await.map_err(js_err)?;
    }
    let (vid, pid, _) = hid_ids(&h);
    let link = WebLink::new(Kind::Hid(h.clone()), "WebHID", vid, pid, hid_output_sizes(&h), 0, log);
    let weak = Rc::downgrade(&link);
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| {
        let id = get(&e, "reportId").as_f64().unwrap_or(0.0) as u8;
        let dv = get(&e, "data");
        let buf = get(&dv, "buffer");
        let off = get(&dv, "byteOffset").as_f64().unwrap_or(0.0) as u32;
        let len = get(&dv, "byteLength").as_f64().unwrap_or(0.0) as u32;
        let bytes = Uint8Array::new_with_byte_offset_and_length(&buf, off, len).to_vec();
        if let Some(l) = weak.upgrade() {
            l.input(id, bytes);
        }
    });
    call(&h, "addEventListener", &["inputreport".into(), cb.as_ref().clone()]).map_err(js_err)?;
    *link._listener.borrow_mut() = Some(cb);
    Ok(Some((link, dev)))
}

/// Show the browser's device chooser.
pub async fn hid_request(log: Logger) -> Result<Option<(Rc<WebLink>, &'static Device)>> {
    let h = hid().ok_or(Error::Msg(no_usb_reason().into()))?;
    let filters = Array::new();
    for (v, p) in devices::hid_filters() {
        let o = js_sys::Object::new();
        let _ = Reflect::set(&o, &"vendorId".into(), &v.into());
        let _ = Reflect::set(&o, &"productId".into(), &p.into());
        filters.push(&o);
    }
    let opts = js_sys::Object::new();
    let _ = Reflect::set(&opts, &"filters".into(), &filters);
    let p = call(&h, "requestDevice", &[opts.into()]).map_err(js_err)?;
    let list = JsFuture::from(p.dyn_into::<Promise>().map_err(js_err)?).await.map_err(js_err)?;
    let list = Array::from(&list).to_vec();
    if list.is_empty() {
        return Ok(None);
    }
    open_hid(list, log).await
}

/// Reconnect to a DAC the user granted before (no chooser).
pub async fn hid_granted(log: Logger) -> Result<Option<(Rc<WebLink>, &'static Device)>> {
    let list: Vec<JsValue> = granted_list()
        .await
        .into_iter()
        .filter(|h| {
            let (v, p, n) = hid_ids(h);
            devices::find(v, p, Some(&n)).is_some()
        })
        .collect();
    if list.is_empty() {
        return Ok(None);
    }
    open_hid(list, log).await
}

/// Calls `f` with the HIDDevice on connect (true) and disconnect (false) events.
pub fn hid_watch(f: impl Fn(bool, JsValue) + 'static) {
    let Some(h) = hid() else { return };
    let f = Rc::new(f);
    for (ev, on) in [("connect", true), ("disconnect", false)] {
        let f = f.clone();
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| f(on, get(&e, "device")));
        let _ = call(&h, "addEventListener", &[ev.into(), cb.as_ref().clone()]);
        cb.forget(); // lives as long as the page
    }
}

// ---- Android USB-host bridge (window.ContourAndroid, see the Android project) -----------------------------

pub fn android() -> Option<JsValue> {
    let w = web_sys::window()?;
    let a = get(&w, "ContourAndroid");
    (!a.is_undefined() && !a.is_null()).then_some(a)
}

pub struct AndroidDevice {
    pub id: String,
    pub dev: &'static Device,
}

pub fn android_list() -> Vec<AndroidDevice> {
    let Some(a) = android() else { return vec![] };
    let s = call(&a, "listDevices", &[]).ok().and_then(|v| v.as_string()).unwrap_or_else(|| "[]".into());
    let v: serde_json::Value = serde_json::from_str(&s).unwrap_or_default();
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|d| {
                    let vid = d["vid"].as_u64()? as u16;
                    let pid = d["pid"].as_u64()? as u16;
                    let dev = devices::find(vid, pid, d["productName"].as_str())?;
                    Some(AndroidDevice { id: d["id"].as_str().unwrap_or("").to_string(), dev })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Ask Android for USB permission and open the device; `on_detach` runs when it is unplugged.
pub async fn android_connect(dev_id: &str, log: Logger, on_detach: impl Fn() + 'static) -> Result<Option<(Rc<WebLink>, &'static Device)>> {
    let a = android().ok_or(Error::Msg("The Android bridge is gone.".into()))?;
    let w = web_sys::window().unwrap();
    let target = android_list().into_iter().find(|d| d.id == dev_id).map(|d| d.dev);
    let cb_name = format!("__contourPerm{}", js_sys::Date::now() as u64);
    let (tx, rx) = futures_channel::oneshot::channel::<String>();
    let tx = RefCell::new(Some(tx));
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |res: JsValue| {
        if let Some(t) = tx.borrow_mut().take() {
            let _ = t.send(res.as_string().unwrap_or_default());
        }
    });
    let _ = Reflect::set(&w, &cb_name.clone().into(), cb.as_ref());
    let opts = serde_json::json!({ "reportId": target.map(|d| d.report_id).unwrap_or(0), "needsAudioStream": target.is_some_and(|d| d.needs_audio_stream) });
    call(&a, "open", &[dev_id.into(), cb_name.clone().into(), opts.to_string().into()]).map_err(js_err)?;
    let res = rx.await.map_err(|_| Error::Msg("USB permission denied".into()))?;
    let _ = Reflect::delete_property(&w.clone().into(), &cb_name.into());
    drop(cb);
    let r: serde_json::Value = serde_json::from_str(&res).unwrap_or_default();
    if r["ok"].as_bool() != Some(true) {
        return Err(Error::Msg(r["error"].as_str().unwrap_or("USB permission denied").into()));
    }
    let vid = r["vid"].as_u64().unwrap_or(0) as u16;
    let pid = r["pid"].as_u64().unwrap_or(0) as u16;
    let Some(dev) = devices::find(vid, pid, r["productName"].as_str()) else { return Ok(None) };
    let sizes = r["descriptor"].as_str().filter(|s| !s.is_empty()).map(|s| output_sizes(&from_hex(s))).unwrap_or_default();
    let fallback = r["maxPacket"].as_u64().map(|m| m.saturating_sub(1) as usize).unwrap_or(0);
    let link = WebLink::new(Kind::Android, "Android USB", vid, pid, sizes, fallback, log);
    let weak = Rc::downgrade(&link);
    let input = Closure::<dyn FnMut(JsValue, JsValue)>::new(move |id: JsValue, h: JsValue| {
        if let Some(l) = weak.upgrade() {
            l.input(id.as_f64().unwrap_or(0.0) as u8, from_hex(&h.as_string().unwrap_or_default()));
        }
    });
    let _ = Reflect::set(&w, &"__contourInput".into(), input.as_ref());
    input.forget();
    let detached = Closure::<dyn FnMut()>::new(on_detach);
    let _ = Reflect::set(&w, &"__contourDetached".into(), detached.as_ref());
    detached.forget();
    if dev.needs_audio_stream {
        let _ = call(&a, "setAudioStream", &[true.into()]);
    }
    Ok(Some((link, dev)))
}

/// Lets the Android app tell the page a DAC was plugged in.
pub fn on_android_attached(f: impl Fn() + 'static) {
    let cb = Closure::<dyn FnMut()>::new(f);
    let _ = Reflect::set(&web_sys::window().unwrap(), &"__contourAttached".into(), cb.as_ref());
    cb.forget();
}

/// Save a file: the Android bridge when present, otherwise a download.
pub fn android_save(name: &str, text: &str) -> bool {
    if let Some(a) = android() {
        if get(&a, "saveFile").is_function() {
            return call(&a, "saveFile", &[name.into(), text.into()]).is_ok();
        }
    }
    false
}

// ---- Demo ---------------------------------------------------------------------------------------------------

pub fn demo(dev: &'static Device, log: Logger) -> Rc<WebLink> {
    WebLink::new(Kind::Demo(RefCell::new(Sim::new(dev))), "Demo", dev.vid, dev.pid, BTreeMap::new(), 0, log)
}

pub fn log_line(dir: &str, id: u8, d: &[u8]) -> String {
    let mut h = spaced_hex(d);
    while h.ends_with(" 00") {
        h.truncate(h.len() - 3);
    }
    format!("{dir} {id:02x} {h}")
}
