# KurvaEQ (web)

This is a side project of combining ContourEQ and Graphworks EQ.

ContourEQ      : https://github.com/Chronosauros/contour
Graphworks EQ  : https://graph.headphones.com/eq

**Live:** https://kurvaeq.vercel.app

KurvaEQ edits parametric EQ profiles and writes them **into USB DAC/amp dongles** over WebHID. The EQ
lives in the dongle, so it keeps working after you unplug it and applies on any phone or computer you
plug it into. The app does not process audio and needs no internet connection.

## Quick start

Open https://kurvaeq.vercel.app, or download `dist/index.html` and open it in **desktop Chrome or Edge**
(Windows, macOS, Linux, ChromeOS). Plug in the DAC → **Connect DAC** (top right). Chrome for Android supports
WebHID from Chrome 158 on Android 17 (API 37) or later (not yet tested with KurvaEQ); older phones, other
Android browsers and iPhone/iPad cannot connect, so use desktop Chrome or Edge there. On a phone you can still
edit profiles.

On Linux, give your user access to the DAC's hidraw device, e.g. `/etc/udev/rules.d/70-kurvaeq.rules`:
```
KERNEL=="hidraw*", ATTRS{idVendor}=="3302", MODE="0666"
KERNEL=="hidraw*", ATTRS{idVendor}=="2972", MODE="0666"
KERNEL=="hidraw*", ATTRS{idVendor}=="0a12", MODE="0666"
```

## Features

- Profile library (icons, notes, duplicate, archive, undoable delete, JSON backup)
- Graph editor: drag nodes, scroll/pinch for Q, double-click to add/remove a band, FREQ/GAIN/Q sliders, undo/redo
- Manual or AUTO preamp (anti-clipping, always rounded down)
- **Hold to send** (0.7 s): write → read back → compare every register → save to the DAC's memory
- **Import profiles from the DAC**: bring the EQ already on the DAC into the library. On FiiO/SnowSky
  DACs, tick any of the USER slots; each one is read and the slot that was active is switched back afterwards
- FiiO/SnowSky USER slots: pick the slot to send to, rename slots on the DAC
- Import/export Equalizer APO / AutoEQ / squig.link text and JSON
- **Graph & AutoEQ**: load a frequency-response measurement and a target, and fit bands within the DAC's limits
- Themes: light, dark, match the system, Monkeytype 9009 and olivia, and Catppuccin Latte, Frappé, Macchiato and Mocha
- Demo mode (simulated DAC) and an HID log

## Supported DACs

| DAC | USB ID | Bands |
|---|---|---|
| CrinEar Protocol Micro | 3302:C20F | 8 |
| CrinEar Protocol Max | 3302:43CC | 10 |
| TRN Black Pearl | 3302:43E8 | 10 |
| TANCHJIM SPACE II | 3302:4381 | 10 |
| EPZ TP65 (experimental) | 3302:4325 | 10 |
| Moondrop Echo-A (experimental) | 3302:12C5 | 8 |
| Moondrop ECHO-B (experimental, write only) | 35D8:149B | 9 |
| FiiO KA15 | 2972:0104 / 0103 | 10 |
| FiiO K13 R2R | 2972:0120 | 10 |
| SnowSky Melody | 2972:0126 | 10 |
| SnowSky Tiny A | 2972:0147 | 10 |
| FiiO JadeAudio JIEZI | 2972:0151 | 10 |
| SnowSky RETRO NANO | 0A12:4007 | 10 |
| FiiO JadeAudio JA11 | 2972:0102 | 5 |

> Not yet tested on real hardware. The protocol bytes are tested against Contour's real device captures
> (`test/`), and every send is read back and verified. Start with a simple profile at low volume.
>
> The ECHO-B is the exception: it answers only on the USB control pipe, which WebHID cannot read, so its
> sends are not verified. Its protocol (Moondrop "gen 1") was proven on a DUSK-SP by Contour and FreeDSP-Studio;
> the ECHO-B's USB ID comes from devicePEQ.

## Development

KurvaEQ is written in Rust. The UI is a [Leptos](https://leptos.dev) app compiled to WebAssembly; the EQ maths,
AutoEQ, text formats and both DAC protocols live in a plain Rust library with no browser code.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # must match the wasm-bindgen crate in Cargo.lock
cargo test -p kurva-core   # protocol, simulated-DAC, import and AutoEQ tests
cargo dist                 # -> dist/index.html (one self-contained file, wasm inlined)
```

If `wasm-opt` (Binaryen) is on your `PATH`, `cargo dist` also shrinks the WebAssembly with it.

| Path | Contents |
|---|---|
| `crates/kurva-core/src/devices.rs` | DAC catalog and limits |
| `crates/kurva-core/src/walkplay.rs` | WalkPlay protocol (CrinEar, TRN, TANCHJIM, EPZ, Echo-A) |
| `crates/kurva-core/src/fiio.rs` | FiiO / JadeAudio / SnowSky protocol |
| `crates/kurva-core/src/dsp.rs`, `autoeq.rs`, `codecs.rs` | Biquad curves, AutoEQ, text import/export |
| `crates/kurva-core/src/sim.rs` | Simulated DAC (demo mode and tests) |
| `crates/kurva-web/src/transport.rs` | WebHID, Android bridge, reply matching |
| `crates/kurva-web/src/app.rs`, `graph.rs`, `theme.rs` | User interface, the canvas graph, themes |
| `web/index.html`, `web/style.css` | Page shell, icons and all design tokens and themes |
| `xtask/` | The `cargo dist` build |

`dist/index.html` is committed, because Vercel has no Rust toolchain. Run `cargo dist` and commit the result
whenever the app changes.

## Deployment

The site is deployed on Vercel from the `main` branch; every push redeploys it. Build settings
(in `vercel.json`) skip the install and build and serve the committed `dist` directory.
The `Permissions-Policy: hid=(self)` header allows WebHID on the page.

## License

Apache-2.0. Contains code ported from Contour (Apache-2.0) and devicePEQ (0BSD); see `NOTICE`.
Unofficial; not affiliated with any of the brands mentioned.
