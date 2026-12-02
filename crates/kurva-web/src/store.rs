//! The library as stored in localStorage. Same key and JSON shape as the JavaScript version, so an existing
//! library loads unchanged.

use kurva_core::devices::{self, Device};
use kurva_core::dsp::Curve;
use kurva_core::model::{Band, FilterType, PreampMode, Profile};
use serde::{Deserialize, Serialize};

pub const KEY: &str = "kurvaeq.v1";
pub const THEME_KEY: &str = "kurvaeq.theme";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnDac {
    pub dev_id: String,
    pub profile_id: String,
    pub hash: i64,
    #[serde(default)]
    pub slot: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    #[default]
    Custom,
    Flat,
    File,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tune {
    #[serde(default)]
    pub tgt_kind: TargetKind,
    #[serde(default = "six")]
    pub bass: f64,
    #[serde(default = "tilt")]
    pub tilt: f64,
    #[serde(default)]
    pub meas: Option<Curve>,
    #[serde(default)]
    pub meas_name: Option<String>,
    #[serde(default)]
    pub tgt: Option<Curve>,
    #[serde(default)]
    pub tgt_name: Option<String>,
}

fn six() -> f64 {
    6.0
}
fn tilt() -> f64 {
    -0.6
}
fn yes() -> bool {
    true
}

impl Default for Tune {
    fn default() -> Self {
        Tune { tgt_kind: TargetKind::Custom, bass: 6.0, tilt: -0.6, meas: None, meas_name: None, tgt: None, tgt_name: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ae {
    #[serde(default = "six")]
    pub boost: f64,
    #[serde(default = "yes")]
    pub shelves: bool,
    #[serde(default)]
    pub bands: Option<usize>,
}

impl Default for Ae {
    fn default() -> Self {
        Ae { boost: 6.0, shelves: true, bands: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lib {
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub current_id: Option<String>,
    #[serde(default)]
    pub target_dev_id: Option<String>,
    #[serde(default)]
    pub on_dac: Option<OnDac>,
    #[serde(default)]
    pub tune: Tune,
    #[serde(default)]
    pub ae: Ae,
}

/// Where an unreadable stored library is kept instead of being overwritten.
pub const BACKUP_KEY: &str = "kurvaeq.v1.unreadable";

/// Parse a stored library one profile at a time, so one bad profile (or bad settings) cannot discard the rest.
fn parse_lib(text: &str) -> Option<Lib> {
    let mut v: serde_json::Value = serde_json::from_str(text).ok()?;
    let list = v.get_mut("profiles")?.as_array_mut().map(std::mem::take)?;
    let profiles: Vec<Profile> = list.into_iter().filter_map(|p| serde_json::from_value(p).ok()).collect();
    fn field<T: serde::de::DeserializeOwned>(v: &serde_json::Value, k: &str) -> Option<T> {
        v.get(k).cloned().and_then(|x| serde_json::from_value(x).ok())
    }
    Some(Lib {
        profiles,
        current_id: field::<Option<String>>(&v, "currentId").flatten(),
        target_dev_id: field::<Option<String>>(&v, "targetDevId").flatten(),
        on_dac: field::<Option<OnDac>>(&v, "onDac").flatten(),
        tune: field(&v, "tune").unwrap_or_default(),
        ae: field(&v, "ae").unwrap_or_default(),
    })
}

pub fn uid() -> String {
    let mut s = String::new();
    for _ in 0..8 {
        let d = (js_sys::Math::random() * 36.0) as u32;
        s.push(std::char::from_digit(d.min(35), 36).unwrap());
    }
    s
}

fn starter_profile(name: &str, sub: &str, icon: &str, bands: Vec<Band>) -> Profile {
    Profile { id: uid(), name: name.into(), sub: sub.into(), icon: icon.into(), bands, ..Profile::new("") }
}

pub fn quick_starts() -> Vec<(&'static str, Vec<Band>)> {
    use FilterType::*;
    vec![
        ("Bass boost", vec![Band::new(LS, 105.0, 6.0, 0.7)]),
        ("Softer vocals", vec![Band::new(PK, 3000.0, -3.0, 1.2), Band::new(PK, 6500.0, -2.0, 2.0)]),
        ("Treble boost", vec![Band::new(HS, 8000.0, 4.0, 0.7)]),
    ]
}

fn flat_profile() -> Profile {
    starter_profile("Flat", "No EQ", "headphones", vec![])
}

fn starters() -> Vec<Profile> {
    let q = quick_starts();
    vec![
        starter_profile("Bass boost", "Starter", "speaker", q[0].1.clone()),
        starter_profile("Softer vocals", "Starter", "mic", q[1].1.clone()),
        starter_profile("Treble boost", "Starter", "bolt", q[2].1.clone()),
        flat_profile(),
    ]
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn read(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn write(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

impl Lib {
    pub fn load() -> Lib {
        let raw = read(KEY);
        let mut l = raw.as_deref().and_then(parse_lib).unwrap_or_else(|| {
            // Keep whatever was stored but could not be read, so the next save does not destroy it.
            if let Some(r) = &raw {
                write(BACKUP_KEY, r);
            }
            Lib {
                profiles: starters(),
                current_id: None,
                target_dev_id: Some(devices::devices()[0].id.into()),
                on_dac: None,
                tune: Tune::default(),
                ae: Ae::default(),
            }
        });
        for p in &mut l.profiles {
            if p.id.is_empty() {
                p.id = uid();
            }
        }
        if !l.profiles.iter().any(|p| !p.archived) {
            l.profiles.insert(0, flat_profile());
        }
        if !l.current_id.as_ref().is_some_and(|id| l.profiles.iter().any(|p| &p.id == id && !p.archived)) {
            l.current_id = l.profiles.iter().find(|p| !p.archived).map(|p| p.id.clone());
        }
        l
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string(self) {
            write(KEY, &s);
        }
    }

    pub fn cur(&self) -> &Profile {
        let id = self.current_id.as_deref().unwrap_or("");
        self.profiles.iter().find(|p| p.id == id).unwrap_or(&self.profiles[0])
    }

    pub fn cur_mut(&mut self) -> &mut Profile {
        let id = self.current_id.clone().unwrap_or_default();
        let i = self.profiles.iter().position(|p| p.id == id).unwrap_or(0);
        &mut self.profiles[i]
    }

    pub fn target_dev(&self) -> &'static Device {
        self.target_dev_id.as_deref().and_then(devices::by_id).unwrap_or(&devices::devices()[0])
    }

    /// Insert at the top and make it current.
    pub fn add(&mut self, mut p: Profile) -> String {
        p.id = uid();
        if p.icon.is_empty() {
            p.icon = "headphones".into();
        }
        let id = p.id.clone();
        self.profiles.insert(0, p);
        self.current_id = Some(id.clone());
        id
    }
}

/// A short fingerprint of what would be written to the DAC (bands, preamp, preamp mode).
pub fn hash_of(p: &Profile) -> i64 {
    let s = serde_json::to_string(&(&p.bands, p.preamp, p.preamp_mode == PreampMode::Manual)).unwrap_or_default();
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h as i64
}

pub const PROFILE_ICONS: [&str; 7] = ["headphones", "music", "mic", "speaker", "bolt", "moon", "star"];

/// Profile icon symbol; legacy emoji icons map to SVG symbols.
pub fn icon_of(p: &Profile) -> &'static str {
    if let Some(i) = PROFILE_ICONS.iter().find(|i| **i == p.icon) {
        return i;
    }
    match p.icon.as_str() {
        "🔊" => "speaker",
        "🎤" => "mic",
        "⚡" => "bolt",
        "🌙" => "moon",
        "⭐" => "star",
        "🎵" | "🎸" | "🎻" | "🥁" => "music",
        _ => "headphones",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_bad_profile_does_not_discard_the_library() {
        // The second profile has a null gain, which is what serde_json writes for NaN.
        let text = r#"{"profiles":[
            {"id":"a","name":"Good","bands":[{"type":"PK","freq":1000,"gain":-3,"q":1,"enabled":true}],"preamp":0,"preampMode":"auto"},
            {"id":"b","name":"Bad","bands":[{"type":"PK","freq":1000,"gain":null,"q":1,"enabled":true}],"preamp":0,"preampMode":"auto"}
        ],"currentId":"a","tune":"not a tune"}"#;
        let l = parse_lib(text).unwrap();
        assert_eq!(l.profiles.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert_eq!(l.current_id.as_deref(), Some("a"));
        assert_eq!(l.tune, Tune::default());
    }
}
