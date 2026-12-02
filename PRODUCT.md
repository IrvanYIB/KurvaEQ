# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Two audiences, served equally:

- **Hobbyists** tuning IEMs and headphones through a USB dongle DAC. They work from frequency-response graphs, AutoEQ/APO text and squig.link measurements, and want exact control of every band.
- **Beginners** who bought a supported dongle and want it to sound better without learning parametric EQ. They want a few sensible presets and a safe way to put one on the DAC.

Both use it on desktop Chrome/Edge (WebHID) and on Android phones through the KurvaEQ Android app (the same web UI in a WebView with a USB-host bridge).

## Product Purpose

Edit parametric EQ profiles and write them into the DAC's own memory, so the EQ plays on any device the dongle is plugged into. Success: the user's curve is on the DAC, verified by read-back, without them fearing they broke anything.

## Positioning

Inspired by ContourEQ (device protocols, hold-to-send, write-then-verify) and Graphworks EQ (graph-based tuning against measurements). One tool covering WalkPlay (CrinEar, TRN, TANCHJIM, EPZ, Moondrop Echo-A) and FiiO/JadeAudio/SnowSky dongles, in the browser, with no account and no internet requirement.

## Operating Context

- Plug dongle in, connect, pick or tune a profile, hold to send, unplug.
- Library of profiles: one per IEM/headphone or per mood.
- Importing measurements (CSV/TXT) and targets; importing APO/AutoEQ text.
- FiiO/SnowSky DACs hold several USER slots with names; WalkPlay DACs hold one bank.
- Users may already have profiles on the DAC from the vendor's app and want them in the library.

## Capabilities and Constraints

- WebHID only on desktop Chromium; Android via the native bridge (`window.ContourAndroid`).
- Writes happen only on an explicit hold-to-send (0.7 s) or slot rename; every send is read back and compared.
- Per-device limits (band count, filter types, gain, Q, preamp range, whole-dB preamp) come from `src/devices.js`.
- Reading a non-active FiiO/SnowSky USER slot requires switching the DAC to it briefly, then restoring the original slot.
- Not yet tested on real hardware; the UI must not overstate certainty.
- Interface language: English.
- Single self-contained `dist/index.html`; deployed on Vercel.

## Brand Commitments

Name: KurvaEQ. Unofficial; not affiliated with any DAC brand. Credits to Contour (Apache-2.0) and devicePEQ (0BSD) stay visible.

Visual standard (user's choice, 2026-12-02): the category standard of EQ graph tools, played straight. Reference products for craft level: squig.link and Graphworks EQ (graph-led screen, measurement and target overlays, a band list with frequency, gain and Q per filter).

## Evidence on Hand

No testimonials, user counts or hardware test results exist; do not invent any. Protocol tests against Contour's captures live in `test/`.

## Product Principles

1. The DAC is never touched without a deliberate action, and every write is verified.
2. Beginners reach "sounds better" in a few taps; experts are never blocked by the simple path.
3. Device limits are shown before they are hit, not after a failed send.
4. The library is the user's: nothing is lost silently, deletes are undoable.

## Accessibility & Inclusion

Light, dark and system-matched themes, plus named themes from Monkeytype (9009, olivia) and Catppuccin (Latte, Frappé, Macchiato, Mocha). Controls usable by keyboard and touch; values editable by typing, not only by dragging.
