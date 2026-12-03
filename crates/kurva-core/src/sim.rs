//! In-memory DAC simulator (demo mode and tests): answers the same frames a real WalkPlay or FiiO DAC answers,
//! so the whole read / send / verify path runs without hardware. Never used when a real DAC is connected.

use crate::devices::{Device, Family, SlotNames};
use crate::fiio::crc8_maxim;
use crate::link::{Error, Link, Matcher, Result};
use crate::num::js_round;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug)]
pub struct WpBand {
    pub freq: u16,
    pub q256: u16,
    pub gain256: i16,
    pub kind: u8,
    pub bq: [u8; 20],
}

#[derive(Clone, Debug, Default)]
pub struct FiBand {
    pub gain10: i16,
    pub freq: u16,
    pub q100: u16,
    pub kind: u8,
}

#[derive(Clone, Debug, Default)]
pub struct FiBank {
    pub preamp10: i16,
    pub count: u8,
    pub bands: Vec<FiBand>,
}

pub struct Sim {
    pub dev: &'static Device,
    pub wp_slot: u8,
    pub wp_preamp: i8,
    pub wp_bands: Vec<WpBand>,
    pub active: u8,
    pub banks: BTreeMap<u8, FiBank>,
    pub names: BTreeMap<u8, String>,
}

/// One reply: report ID and data.
pub type Reply = (u8, Vec<u8>);

impl Sim {
    pub fn new(dev: &'static Device) -> Self {
        let mut s = Sim { dev, wp_slot: 0, wp_preamp: 0, wp_bands: vec![], active: 0, banks: BTreeMap::new(), names: BTreeMap::new() };
        if dev.family == Family::WalkPlay {
            s.wp_bands = dev.flat.iter().take(dev.bands).map(|(f, q)| WpBand { freq: *f as u16, q256: js_round(q * 256.0) as u16, gain256: 0, kind: 2, bq: [0; 20] }).collect();
        } else {
            let sl = &dev.slots;
            s.active = sl.user[0];
            for slot in sl.user.iter().copied().chain(sl.bypass) {
                s.banks.insert(slot, FiBank { preamp10: 0, count: dev.bands as u8, bands: vec![FiBand { gain10: 0, freq: 100, q100: 100, kind: 0 }; dev.bands] });
            }
            for (i, u) in sl.user.iter().enumerate() {
                s.names.insert(*u, format!("USER{}", i + 1));
            }
        }
        s
    }

    fn padded(bytes: &[u8]) -> Vec<u8> {
        let mut d = vec![0u8; 63.max(bytes.len())];
        d[..bytes.len()].copy_from_slice(bytes);
        d
    }

    /// Feed one output report; returns the input reports the DAC answers with.
    pub fn handle(&mut self, rid: u8, d: &[u8]) -> Vec<Reply> {
        let mut d = d.to_vec();
        if d.len() < 63 {
            d.resize(63, 0);
        }
        match self.dev.family {
            Family::WalkPlay => self.wp_frame(&d),
            Family::Fiio => self.fiio_frame(rid, &d),
            Family::MoondropGen1 => vec![], // answers on the control pipe only, which the browser cannot read
        }
    }

    fn wp_frame(&mut self, d: &[u8]) -> Vec<Reply> {
        let r = |b: &[u8]| vec![(0x4B, Self::padded(b))];
        if d[0] == 0x80 {
            return match d[1] {
                0x0C => r(&[0x80, 0x0C, 0, 0x31, 0x2E, 0x34]),
                0x03 => r(&[0x80, 0x03, 0x02, 0x00, self.wp_preamp as u8]),
                0x09 => {
                    let i = if d[2] == 0 && d[3] == 0 { d[4] } else { 0 };
                    let Some(b) = self.wp_bands.get(i as usize) else { return vec![] };
                    let g = b.gain256 as u16;
                    let mut out = vec![0x80, 0x09, 0, 0, i, 0, 0];
                    out.extend_from_slice(&b.bq);
                    out.extend([b.freq as u8, (b.freq >> 8) as u8, b.q256 as u8, (b.q256 >> 8) as u8, g as u8, (g >> 8) as u8, b.kind, 0, self.wp_slot, 0]);
                    r(&out)
                }
                _ => vec![],
            };
        }
        if d[0] == 0x01 && d[1] == 0x09 {
            if let Some(b) = self.wp_bands.get_mut(d[4] as usize) {
                b.bq.copy_from_slice(&d[7..27]);
                b.freq = d[27] as u16 | (d[28] as u16) << 8;
                b.q256 = d[29] as u16 | (d[30] as u16) << 8;
                b.gain256 = (d[31] as u16 | (d[32] as u16) << 8) as i16;
                b.kind = d[33];
            }
        } else if d[0] == 0x01 && d[1] == 0x03 {
            self.wp_preamp = d[4] as i8;
        }
        vec![]
    }

    fn name_slot(&self, idx: u8) -> u8 {
        let s = &self.dev.slots;
        if s.names == SlotNames::Slot {
            idx
        } else {
            let mut u = s.user.clone();
            u.sort();
            u.get(idx as usize).copied().unwrap_or(0)
        }
    }

    fn fiio_frame(&mut self, id: u8, d: &[u8]) -> Vec<Reply> {
        let (cmd, len) = (d[4], d[5] as usize);
        let data: Vec<u8> = d[6..6 + len].to_vec();
        let get = d[0] == 0xBB;
        let seq = d[3];
        let out = |bytes: &[u8]| {
            let mut body = vec![if get { 0xBB } else { 0xAA }, if get { 0x0B } else { 0x0A }, 0, seq, cmd, bytes.len() as u8];
            body.extend_from_slice(bytes);
            let c = crc8_maxim(&body);
            body.extend([c, 0xEE]);
            vec![(id, Self::padded(&body))]
        };
        let active = self.active;
        if get {
            let Some(bank) = self.banks.get(&active) else { return vec![] };
            return match cmd {
                0x16 => out(&[active]),
                0x18 => out(&[bank.count]),
                0x17 => out(&(bank.preamp10 as u16).to_be_bytes()),
                0x15 => {
                    let Some(b) = bank.bands.get(data[0] as usize) else { return vec![] };
                    let g = (b.gain10 as u16).to_be_bytes();
                    out(&[data[0], g[0], g[1], (b.freq >> 8) as u8, b.freq as u8, (b.q100 >> 8) as u8, b.q100 as u8, b.kind])
                }
                0x30 => {
                    let slot = self.name_slot(data[0]);
                    let mut nm = vec![data[0]];
                    nm.extend(self.names.get(&slot).map(|s| s.as_bytes().to_vec()).unwrap_or_default());
                    nm.resize(10.max(nm.len()), 0);
                    out(&nm)
                }
                _ => vec![],
            };
        }
        match cmd {
            0x16 => {
                if self.banks.contains_key(&data[0]) {
                    self.active = data[0];
                }
            }
            0x17 => {
                if let Some(b) = self.banks.get_mut(&active) {
                    b.preamp10 = i16::from_be_bytes([data[0], data[1]]);
                }
            }
            0x18 => {
                let min = if self.dev.fixed_band_count { self.dev.bands as u8 } else { 0 };
                if let Some(b) = self.banks.get_mut(&active) {
                    b.count = data[0].max(min);
                }
            }
            0x15 => {
                if let Some(b) = self.banks.get_mut(&active).and_then(|b| b.bands.get_mut(data[0] as usize)) {
                    *b = FiBand {
                        gain10: i16::from_be_bytes([data[1], data[2]]),
                        freq: u16::from_be_bytes([data[3], data[4]]),
                        q100: u16::from_be_bytes([data[5], data[6]]),
                        kind: data[7],
                    };
                }
            }
            0x30 => {
                let slot = self.name_slot(data[0]);
                self.names.insert(slot, data[1..].iter().filter(|x| **x != 0).map(|x| *x as char).collect());
            }
            0x19 => return vec![(id, vec![0x00, 0xEE, 0x00, seq, 0x00])],
            _ => {}
        }
        if self.dev.consume_echoes {
            return vec![(id, Self::padded(&d[..8 + len]))];
        }
        vec![]
    }
}

/// A synchronous [`Link`] over the simulator, for tests: replies are available as soon as a report is sent.
pub struct SimLink {
    pub sim: RefCell<Sim>,
    inbox: RefCell<VecDeque<Reply>>,
    /// Called before each report reaches the simulator (lets a test press "DAC buttons" mid-sequence).
    #[allow(clippy::type_complexity)]
    pub hook: RefCell<Option<Box<dyn FnMut(&mut Sim, &[u8])>>>,
    /// Cut every reply to at most this many bytes (tests a DAC that sends short reports).
    pub max_reply: std::cell::Cell<Option<usize>>,
}

impl SimLink {
    pub fn new(dev: &'static Device) -> Self {
        SimLink { sim: RefCell::new(Sim::new(dev)), inbox: RefCell::new(VecDeque::new()), hook: RefCell::new(None), max_reply: std::cell::Cell::new(None) }
    }
    fn deliver(&self, rid: u8, data: &[u8]) {
        self.inbox.borrow_mut().clear(); // earlier replies had nobody waiting
        let mut sim = self.sim.borrow_mut();
        if let Some(h) = self.hook.borrow_mut().as_mut() {
            h(&mut sim, data);
        }
        let mut r = sim.handle(rid, data);
        if let Some(n) = self.max_reply.get() {
            r.iter_mut().for_each(|(_, d)| d.truncate(n));
        }
        self.inbox.borrow_mut().extend(r);
    }
}

impl Link for SimLink {
    async fn send(&self, rid: u8, data: &[u8]) -> Result<()> {
        self.deliver(rid, data);
        Ok(())
    }
    async fn request(&self, rid: u8, data: &[u8], m: Matcher, _timeout: u32) -> Result<Vec<u8>> {
        self.deliver(rid, data);
        let mut inbox = self.inbox.borrow_mut();
        while let Some((id, d)) = inbox.pop_front() {
            if m(id, &d) {
                return Ok(d);
            }
        }
        Err(Error::Timeout)
    }
    async fn sleep(&self, _ms: u32) {}
    async fn drain(&self, _rid: u8, _quiet: u32) {}
}
