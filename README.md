# KurvaEQ (web)

This is just an experiment combining ContourEQ and Graphworks EQ.

ContourEQ      : https://github.com/Chronosauros/contour
Graphworks EQ  : https://graph.headphones.com/eq

**Live:** https://kurvaeq.vercel.app

KurvaEQ edits parametric EQ profiles and writes them **into USB DAC/amp dongles** over WebHID. The EQ
lives in the dongle, so it keeps working after you unplug it and applies on any phone or computer you
plug it into. The app does not process audio and needs no internet connection.

## Quick start

Open https://kurvaeq.vercel.app, or download `dist/index.html` and open it in **desktop Chrome or Edge**
(Windows, macOS, Linux, ChromeOS). Plug in the DAC → **Connect DAC** (top right). Mobile browsers
(Chrome for Android, Safari) do not support WebHID.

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
- Light, dark, or match-the-system theme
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
| FiiO KA15 | 2972:0104 / 0103 | 10 |
| FiiO K13 R2R | 2972:0120 | 10 |
| SnowSky Melody | 2972:0126 | 10 |
| SnowSky Tiny A | 2972:0147 | 10 |
| FiiO JadeAudio JIEZI | 2972:0151 | 10 |
| SnowSky RETRO NANO | 0A12:4007 | 10 |
| FiiO JadeAudio JA11 | 2972:0102 | 5 |

> Not yet tested on real hardware. The protocol bytes are tested against Contour's real device captures
> (`test/`), and every send is read back and verified. Start with a simple profile at low volume.

## Development

```bash
npm install
npm test            # protocol, simulated-DAC, import and AutoEQ tests
node build.mjs      # -> dist/index.html (one self-contained file)
```

| File | Contents |
|---|---|
| `src/devices.js` | DAC catalog and limits |
| `src/walkplay.js` | WalkPlay protocol (CrinEar, TRN, TANCHJIM, EPZ, Echo-A) |
| `src/fiio.js` | FiiO / JadeAudio / SnowSky protocol |
| `src/transport.js` | WebHID, Android bridge, reply matching |
| `src/dsp.js`, `src/graph.js` | Biquad curves and the interactive graph |
| `src/autoeq.js`, `src/codecs.js` | AutoEQ, text import/export |
| `src/sim.js` | Simulated DAC (demo mode and tests) |
| `src/app.js`, `src/index.html`, `src/style.css` | User interface |

## Deployment

The site is deployed on Vercel from the `main` branch; every push redeploys it. Build settings
(also in `vercel.json`): install `npm ci`, build `npm test && node build.mjs`, output directory `dist`.
The `Permissions-Policy: hid=(self)` header allows WebHID on the page.

## License

Apache-2.0. Contains code ported from Contour (Apache-2.0) and devicePEQ (0BSD); see `NOTICE`.
Unofficial; not affiliated with any of the brands mentioned.
