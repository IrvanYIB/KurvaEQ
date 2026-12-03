//! KurvaEQ core: everything that does not touch the browser.
//!
//! EQ maths (`dsp`), AutoEQ (`autoeq`), text formats (`codecs`), the DAC catalog (`devices`) and the two
//! HID protocols (`walkplay`, `fiio`). Protocol code is a port of Contour (Apache-2.0), itself built on
//! devicePEQ (0BSD); see NOTICE. The sessions talk to a DAC through the [`link::Link`] trait, so the same
//! code runs against WebHID, the Android bridge, the demo simulator ([`sim`]) and the tests.

pub mod autoeq;
pub mod codecs;
pub mod devices;
pub mod dsp;
pub mod fiio;
pub mod gen1;
pub mod hid;
pub mod link;
pub mod model;
pub mod num;
pub mod sim;
pub mod walkplay;

pub use model::{Band, FilterType, PreampMode, Profile};
