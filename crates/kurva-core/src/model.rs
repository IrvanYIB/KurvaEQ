//! Profiles and bands. The JSON shape is the one KurvaEQ has always stored, so existing libraries load as is.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum FilterType {
    PK,
    LS,
    HS,
    LP,
    HP,
    BP,
    AP,
}

impl FilterType {
    pub const ALL: [FilterType; 7] = [Self::PK, Self::LS, Self::HS, Self::LP, Self::HP, Self::BP, Self::AP];
    pub fn is_shelf(self) -> bool {
        matches!(self, Self::LS | Self::HS)
    }
    /// Pass and all-pass filters have no gain.
    pub fn is_pass(self) -> bool {
        matches!(self, Self::LP | Self::HP | Self::BP | Self::AP)
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::PK => "PK",
            Self::LS => "LS",
            Self::HS => "HS",
            Self::LP => "LP",
            Self::HP => "HP",
            Self::BP => "BP",
            Self::AP => "AP",
        }
    }
    pub fn from_code(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.code() == s)
    }
    /// Sentence-case label for the UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::PK => "Peak",
            Self::LS => "Low shelf",
            Self::HS => "High shelf",
            Self::LP => "Low pass",
            Self::HP => "High pass",
            Self::BP => "Band pass",
            Self::AP => "All pass",
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    #[serde(rename = "type")]
    pub kind: FilterType,
    pub freq: f64,
    #[serde(default)]
    pub gain: f64,
    pub q: f64,
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl Band {
    pub fn new(kind: FilterType, freq: f64, gain: f64, q: f64) -> Self {
        Band { kind, freq, gain, q, enabled: true }
    }
    /// Gain as the filter sees it (0 for pass types).
    pub fn eff_gain(&self) -> f64 {
        if self.kind.is_pass() {
            0.0
        } else {
            self.gain
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PreampMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sub: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default, rename = "preampMode")]
    pub preamp_mode: PreampMode,
    #[serde(default)]
    pub preamp: f64,
    #[serde(default)]
    pub bands: Vec<Band>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
}

impl Profile {
    pub fn new(name: &str) -> Self {
        Profile {
            id: String::new(),
            name: name.into(),
            sub: String::new(),
            icon: "headphones".into(),
            preamp_mode: PreampMode::Auto,
            preamp: 0.0,
            bands: vec![],
            archived: false,
        }
    }
    pub fn active_bands(&self) -> impl Iterator<Item = &Band> {
        self.bands.iter().filter(|b| b.enabled)
    }
}
