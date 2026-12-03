---
name: KurvaEQ
description: Parametric EQ editor that writes verified profiles into a USB dongle DAC; one graph-led working screen.
colors:
  ground: "#f4f5f7"
  ground-dark: "#0f1113"
  surface: "#ffffff"
  surface-dark: "#171a1d"
  surface-sunken: "#f1f2f5"
  surface-sunken-dark: "#1e2226"
  hover: "#eceef2"
  hover-dark: "#23282d"
  hairline: "#dde0e5"
  hairline-dark: "#2a2f35"
  hairline-strong: "#c3c8d0"
  hairline-strong-dark: "#3b424a"
  ink: "#15181c"
  ink-dark: "#e8ebee"
  muted: "#5a626c"
  muted-dark: "#9aa3ad"
  accent: "#2459d6"
  accent-dark: "#6e9dff"
  accent-hover: "#1d4bb8"
  accent-hover-dark: "#8cb2ff"
  accent-ink: "#ffffff"
  accent-ink-dark: "#0a1430"
  accent-soft: "rgb(36 89 214 / .10)"
  accent-soft-dark: "rgb(110 157 255 / .14)"
  ok: "#18794a"
  ok-dark: "#4cc38a"
  ok-soft: "rgb(24 121 74 / .10)"
  ok-soft-dark: "rgb(76 195 138 / .14)"
  warn: "#8f5600"
  warn-dark: "#e8b84a"
  warn-soft: "rgb(176 106 0 / .10)"
  warn-soft-dark: "rgb(232 184 74 / .12)"
  bad: "#b3261e"
  bad-dark: "#ff8a7a"
  bad-soft: "rgb(179 38 30 / .08)"
  bad-soft-dark: "rgb(255 138 122 / .12)"
  graph-grid: "#e7e9ed"
  graph-grid-dark: "#24292e"
  graph-node: "#ffffff"
  graph-node-dark: "#2a3036"
  series-measurement: "#8b939d"
  series-measurement-dark: "#7c8590"
  series-target: "#c25e10"
  series-target-dark: "#f0a35e"
  series-result: "#0f766e"
  series-result-dark: "#3fd2bd"
typography:
  title:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "20px"
    fontWeight: 700
    lineHeight: 1.45
    letterSpacing: "-0.015em"
  heading:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "16px"
    fontWeight: 650
    lineHeight: 1.45
  section:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "15px"
    fontWeight: 650
    lineHeight: 1.45
  body:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
    fontFeature: "tnum"
  control:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "14px"
    fontWeight: 550
    lineHeight: 1.45
  label:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "13px"
    fontWeight: 650
    lineHeight: 1.45
  caption:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 1.45
  micro:
    fontFamily: "system-ui, -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif"
    fontSize: "11px"
    fontWeight: 650
    lineHeight: 1.3
  mono:
    fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  focus: "4px"
  xs: "5px"
  sm: "6px"
  md: "7px"
  lg: "10px"
  pill: "999px"
spacing:
  2xs: "2px"
  xs: "6px"
  sm: "8px"
  md: "12px"
  lg: "14px"
  xl: "16px"
  2xl: "20px"
components:
  button:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: "0 14px"
    height: "36px"
  button-hover:
    backgroundColor: "{colors.hover}"
  button-small:
    rounded: "{rounded.md}"
    padding: "0 11px"
    height: "32px"
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: "0 14px"
    height: "36px"
  button-primary-hover:
    backgroundColor: "{colors.accent-hover}"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.muted}"
    rounded: "{rounded.md}"
    padding: "0 11px"
    height: "32px"
  icon-button:
    backgroundColor: "transparent"
    textColor: "{colors.muted}"
    rounded: "{rounded.md}"
    size: "36px"
  input:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
    padding: "0 9px"
    height: "34px"
  segmented:
    backgroundColor: "{colors.surface-sunken}"
    rounded: "{rounded.md}"
    padding: "3px"
  segmented-option:
    textColor: "{colors.muted}"
    rounded: "{rounded.xs}"
    padding: "0 12px"
    height: "28px"
  segmented-option-selected:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
  panel:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.lg}"
  menu:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.lg}"
    padding: "5px"
    width: "200px"
  menu-item:
    rounded: "{rounded.sm}"
    padding: "0 10px"
    height: "34px"
  dac-status:
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: "0 14px"
    height: "36px"
  send-button:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    rounded: "{rounded.lg}"
    padding: "0 22px"
    height: "44px"
    width: "200px"
  send-button-idle:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
  send-button-done:
    backgroundColor: "{colors.ok-soft}"
    textColor: "{colors.ok}"
  band-index:
    backgroundColor: "{colors.surface-sunken}"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    size: "26px"
  band-index-selected:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
  badge:
    backgroundColor: "{colors.ok-soft}"
    textColor: "{colors.ok}"
    rounded: "{rounded.pill}"
    padding: "1px 7px 1px 5px"
  sheet:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    width: "440px"
---

# Design System: KurvaEQ

## Overview

**Creative North Star: "The Bench Instrument"**

KurvaEQ looks like the tools its users already trust: squig.link and Graphworks EQ, played straight. One working screen holds everything. A white graph panel sits on a cool grey ground, every band is a row of plain inputs beneath it, and the DAC is a status pill in the top bar. Nothing is ornamental; the curve is the picture, and the numbers that make it are always in view and always editable by typing.

The system is a category standard by deliberate choice. Neutral greys carry the structure, a single blue marks what is selected, what has focus and the one primary action, and green, amber and red appear only when the DAC, a send or a value has something to say. Density is that of a desktop tool (36 px controls, 13 to 15 px text) and holds on a phone by stacking, not by shrinking.

Light, dark and system-matched themes are one set of paired tokens, not two designs. Every colour is a `light-dark()` pair on `:root`, switched by `color-scheme` and a `data-theme` override, and the canvas graph reads the same tokens at draw time. Six named themes (Monkeytype 9009 and olivia, Catppuccin Latte, Frappé, Macchiato and Mocha) re-map the same tokens; they never add new roles.

**Key Characteristics:**
- Graph-led single screen: library, graph, band table, preamp, pinned send bar.
- Neutral grey grounds, one blue accent, state colours reserved for state.
- System UI sans with tabular numerals; sentence case throughout; no display type.
- Hairline-bordered panels with near-flat shadows; floating layers get the only real shadow.
- Two radii doing almost all the work: 10 px containers, 7 px controls.
- Writes are physical: the primary action is a hold, with a visible fill.

## Colors

A cool neutral grey family with one saturated blue, plus three state hues and three graph series hues, each defined as a light/dark pair.

### Primary
- **Instrument Blue** (accent / accent-dark): the selection and action colour. The EQ curve, the selected band's node, index chip and row tint, focus rings and input focus borders, the Hold to send button, the "Create profile from AutoEQ" button, each sheet's confirming button, checked menu items, links, and the logo tile. **Pressed Blue** (accent-hover) is its hover. **Blue Wash** (accent-soft) is its 10 to 14 % tint for selected rows, the selected band's area fill on the graph, the current library item and the focus halo.
- **Accent Ink** (accent-ink): text on solid blue; white in light, deep navy in dark so the lighter dark-mode blue keeps contrast.

### Neutral
- **Bench Grey** (ground): the page ground behind panels, and the send bar's frosted base.
- **Panel White** (surface): panels, top bar, library, sheets, menus, inputs and default buttons.
- **Sunken Grey** (surface-sunken): segmented-control troughs, band index chips, disabled inputs, log blocks, progress tracks, row hover in the band table.
- **Hover Grey** (hover): hover fill for buttons, icon buttons, menu items and library rows.
- **Hairline** (hairline): every panel border, divider and table rule. **Strong Hairline** (hairline-strong) outlines controls: buttons, inputs, selects, the DAC pill.
- **Ink** (ink) for text; **Slate** (muted) for secondary text, units, column heads, icons at rest, legends and graph axis labels.

### State
- **Verified Green** (ok): DAC connected dot, "Sent" state of the send button, the "on DAC" badge, active-slot markers.
- **Amber** (warn): busy DAC dot (pulsing) and warning notices.
- **Signal Red** (bad): invalid inputs, error notices, destructive menu items and buttons.
- Each has a soft tint (`-soft`, 8 to 14 %) used as the fill behind its own text, with a border mixed at 30 to 35 % of the hue.

### Graph series
- **Grid** (graph-grid): log-frequency and dB grid; decade lines and 0 dB at 90 % opacity, the rest at 35 %.
- **Node** (graph-node): unselected band node fill, ringed in the curve blue.
- **Measurement** grey (series-measurement, solid 1.5 px), **Target** orange (series-target, dashed 6/4, 1.5 px), **Measurement + EQ** teal (series-result, solid 2 px). These three exist only on the graph and in its legend.

### Named Rules
**The One Blue Rule.** Blue means "selected, focused, or the primary action". One solid-blue button per region at most; everything else is a neutral button.

**The State-Only Rule.** Green, amber and red appear in UI chrome only to report DAC, send or validation state. The orange and teal graph series are data colours and stay inside the graph and its legend.

**The Paired Token Rule.** Every colour is a `light-dark()` pair on `:root`. Canvas code resolves tokens through the probe element (`theme::color("--token")` in Rust); no hex literals in Rust or in component CSS.

**The Named Theme Rule.** A named theme is one block, `:root[data-theme="<id>"], [data-swatch="<id>"]`, that sets `color-scheme` and every colour token with plain hex values; it is the only place outside `:root` where colour literals live. The block maps the source palette onto existing roles (Catppuccin: crust ground, base surface, mantle sunken, surface0 hover and hairline, surface1 strong hairline, blue accent, lavender hover, green/yellow/red state, peach target, teal result). In a named theme the accent is the theme's own main colour, so the One Blue Rule reads "one accent" there (9009's accent is ink, with the caret green as its wash). Light named themes darken state and muted colours until text holds 4.5:1 on the surface. The theme menu shows each named theme as a swatch styled by its own block.

## Typography

**Body Font:** system-ui (with -apple-system, Segoe UI, Roboto, Helvetica Neue, Arial, sans-serif)
**Mono Font:** ui-monospace (with SFMono-Regular, Menlo, Consolas) for pasted EQ text and the device log only.

**Character:** The platform's own UI face, so the tool feels native on Windows, macOS and Android. Hierarchy comes from weight (400, 550, 600, 650, 700) and small size steps, never from a second family or from case.

### Hierarchy
- **Title** (700, 20 px, -0.015em; 18 px under 640 px): the editable profile name. The largest type in the app.
- **Heading** (650, 16 px): sheet titles, the device name card. The brand wordmark uses 700 at 16 px (15 px narrow) with -0.01em.
- **Section** (650, 15 px): panel headings such as "Bands", followed by a 13 px muted count.
- **Body** (400, 15 px root, 14 px in panels and sheets, line-height 1.45): running text; notices at 13.5 px; empty-state text capped at 60ch.
- **Control** (550, 14 px; 13 px small): buttons, menu items, inputs. Segmented options are 13 px (12.5 px small) at 550.
- **Label** (650, 13 px, muted): sub-section heads in sheets and the measurement panel. Column heads are 12 px at 600, muted.
- **Caption** (400, 12 to 12.5 px, muted): hints, units, legends, sub-lines, fine print (line-height 1.5).
- **Micro** (650, 11 to 11.5 px): badges, slot "active" markers; graph axis labels at 11 px 400 and node numbers at 11 px 600.

### Named Rules
**The Tabular Rule.** Numerals are tabular body-wide (`font-variant-numeric: tabular-nums` on `body`) so band values, slot lists and readouts line up. Number fields are right-aligned with the unit (Hz, dB) set inside the field at the right edge in caption size.

**The Sentence-Case Rule.** Every heading, label and button is sentence case at normal tracking. Emphasis is weight, not capitals or letter-spacing.

## Layout

A sticky 56 px top bar (brand left; DAC status pill and theme menu right) over a two-column shell: a 272 px library sidebar with a hairline right border, and an editor column capped at 1180 px with 16 px top and 20 px side padding and a 14 px vertical gap. The editor stacks the profile row, the graph panel (graph area `clamp(220px, 38vh, 380px)`), the bands panel, and a send bar pinned to the bottom of the viewport (sticky, frosted 88 % ground with 10 px backdrop blur, hairline top border).

The band table is a CSS grid row: index chip 34 px, on/off 30 px, type `minmax(120px, 1.3fr)`, frequency, gain and Q each `minmax(86px, 1fr)`, remove 36 px, 8 px gaps, rows divided by hairlines.

Spacing runs on small steps: 2, 6, 8, 12, 14, 16, 20 px. Panel heads pad 12/14/10/16; table rows 6/14/6/12; sheet bodies 18/20/28 with 22 px between sections.

Responsive behaviour (breakpoints 1080, 860, 640 px):
- **≤1080:** the measurement/target/AutoEQ panel goes from three columns to one.
- **≤860:** the library becomes an off-canvas drawer (min(320px, 86vw), slides from the left over a scrim) opened from a top-bar menu button; editor padding drops to 12 px.
- **≤640:** each band row reflows into two lines: index, on/off, type and remove on top; frequency, gain and Q in three equal columns below with their own 11.5 px labels. The graph fixes at 240 px; the send button drops its minimum width.

Sheets (DAC, text import) are right-side dialogs, min(440px, 100vw) wide and full height.

## Elevation & Depth

Depth is structural, not atmospheric. Panels sit on the grey ground separated by a 1 px hairline border and an almost-invisible 1 px shadow; colour contrast between ground and surface does most of the work, especially in dark mode where the shadow is near-black. Real shadow is reserved for things that float above the page.

### Shadow Vocabulary
- **Rest** (`--shadow`; light `0 1px 2px rgb(16 24 40 / .06)`, dark `0 1px 2px rgb(0 0 0 / .4)`): panels and the selected segmented option.
- **Pop** (`--shadow-pop`; light `0 8px 24px rgb(16 24 40 / .14)`, dark `0 10px 30px rgb(0 0 0 / .5)`): menus, sheets, the toast and the mobile library drawer.
- **Scrim** (`rgb(10 12 16 / .38)`): behind sheets and the mobile drawer.
- **Focus halo** (`0 0 0 3px` accent-soft, or bad-soft on an invalid field): inputs on focus. Other controls get a 2 px accent outline at 2 px offset.

### Named Rules
**The Hairline-First Rule.** Separate with a 1 px hairline before reaching for shadow. Pop shadow is for layers above the page only; nothing at rest on the page gets it.

## Shapes

Gently rounded rectangles throughout. Containers (panels, menus, device cards, slot lists, the toast, the send button, the profile icon tile) use 10 px; controls (buttons, inputs, selects, segmented troughs, library rows, icon buttons, icon pickers, notices) use 7 px; the parts inside them step down to 6 px (menu items, inline name fields) and 5 px (segmented options). Full pills are kept for status: the DAC status button, badges and status dots. Full circles are kept for band identity: the index chip in the table and the numbered node on the graph. Borders are always 1 px solid; the graph curve is a 2.5 px line, and icons are 1.8 px round-capped, round-joined strokes.

### Named Rules
**The Two-Radius Rule.** 10 px holds things, 7 px is something you press or type into. Pills mean status; circles mean a band.

## Components

### Buttons
Plain, outlined and quiet; one blue button where an action matters.
- **Shape:** 7 px radius, 1 px strong-hairline border, 36 px tall (32 px small), 14 px control type at 550, 6 px gap to a 16 px leading icon.
- **Default:** surface fill, ink text; hover fills with hover grey. Disabled at 50 % opacity.
- **Primary:** solid blue with accent-ink text and matching border; hover deepens to accent-hover.
- **Ghost:** transparent and borderless, muted text; hover gains hover grey and ink text. An expanded ghost toggle takes the blue wash and blue text.
- **Danger:** default button with red text.
- **Icon button:** 36 px square, borderless, muted icon; hover grey on hover; disabled at 35 %.
- **Link:** blue 13 px text, underline offset 3 px at 40 % blue, full blue on hover. Used for secondary library actions (back up, restore).
- **Transitions:** background and border colour at 150 ms.

### Segmented control
- **Style:** sunken-grey trough with 3 px padding and 2 px gap, hairline border, 7 px radius; options 28 px (26 small), 5 px radius, muted text.
- **State:** the checked option lifts to surface fill, ink text and the rest shadow. Used for preamp Auto/Manual and target kind.

### Inputs / Fields
- **Style:** 34 px, 1 px strong hairline, surface fill, 7 px radius, 9 px side padding, blue caret. Selects use a drawn two-triangle chevron in muted grey. Range and checkbox use the accent colour natively.
- **Hover:** border darkens to muted.
- **Focus:** blue border plus the 3 px blue-wash halo; no outline.
- **Error:** red border and red-wash halo, with a notice under the band table.
- **Disabled:** sunken fill, muted text, plain hairline.
- **Inline name fields:** the profile name and note look like text until hovered (hairline appears) or focused (blue border, surface fill).

### Panels
- **Corner Style:** 10 px.
- **Background:** surface on the ground.
- **Shadow Strategy:** rest shadow (see Elevation).
- **Border:** 1 px hairline; internal sections divided by hairlines, never by gaps or tints.
- **Internal Padding:** 12 to 16 px.

### Navigation
- **Top bar:** 56 px, surface, hairline bottom; brand tile is a 26 px blue rounded square carrying the white curve mark.
- **DAC status button:** pill, strong hairline, 13.5 px at 600, 8 px dot (strong hairline grey when disconnected, green when connected, pulsing amber when busy) and the device and slot name, truncated with an ellipsis.
- **Library:** rows are a 32 px icon tile, name (14 px 600) over sub-line (12 px muted), and a 54 × 22 px mini-curve; hover grey on hover; the current profile takes the blue wash, a surface icon tile and a blue icon and mini-curve.
- **Menus:** anchored 6 px below their button, surface, hairline, 10 px radius, pop shadow, 34 px items with a muted leading icon; the checked item is blue at 600; destructive items are red.

### Notices and toast
- **Notice:** 7 px radius, state-soft fill, state-coloured text, 30 % state border, 18 px icon column; red by default, amber for warnings.
- **Toast:** inverted (ink fill, ground text), 10 px radius, pop shadow, centred above the send bar; its action is a 700-weight button in a blue mixed toward the ground.

### Frequency-response graph (signature)
A canvas inside the graph panel. Log frequency from 20 Hz to 20 kHz, dB range auto-fitting to the curve and overlays in 6 dB steps (12 dB beyond a 30 dB span), with a minus sign for negatives. The EQ curve is a 2.5 px blue line; the selected band's own response fills in the blue wash. Nodes are 9.5 px radius circles (graph-node fill, blue 1.75 px ring, number inside); the selected node grows to 11 px, fills blue with a surface ring and accent-ink number; disabled bands draw at 35 %. The legend below uses 16 px line swatches (dashed for the target), with a muted interaction hint on wide screens.

### Band table
Each band is one hairline-divided row: a circular 26 px index chip (sunken, strong hairline; blue with accent-ink when selected), an on/off checkbox, a type select, and frequency, gain and Q number fields with units. Row hover is the sunken grey; the selected row is the blue wash, kept in step with the selected graph node. Disabled bands mute their values.

### Hold to send (signature)
- **Shape:** 44 px tall, 10 px radius, at least 200 px wide, 15 px at 650; the largest control on screen, right-aligned in the pinned send bar beside the slot select.
- **Ready:** solid blue. Holding sweeps a translucent fill across the button over 700 ms (linear); release early cancels. While sending and verifying the fill tracks progress at 250 ms ease-out.
- **Idle (no DAC):** default-button styling.
- **Done:** green wash, green text and a 35 % green border, with a check icon and "Sent · hold to resend".
- **Reduced motion:** the fill shows full immediately instead of sweeping.

### Sheets
Right-hand dialogs that slide in 24 px with a fade over 220 ms (`cubic-bezier(.2, .8, .2, 1)`), surface fill, hairline left edge, pop shadow over the scrim. Head row with title and close icon button, then sections of label-plus-content. Device cards and slot lists are hairline boxes at 10 px; slot rows are a checkbox, slot label, name and a green "active" marker.

## Do's and Don'ts

### Do:
- **Do** take every colour from the paired `:root` tokens, and read them in canvas code through `cssColor()` so all three themes stay correct.
- **Do** keep blue for selection, focus, the curve and the single primary action in a region (Hold to send, Create profile from AutoEQ, a sheet's confirming action such as Connect DAC, Import or Save to DAC).
- **Do** separate regions with 1 px hairlines inside 10 px panels; reserve the pop shadow for menus, sheets, the toast and the mobile drawer.
- **Do** use 7 px radius for anything pressed or typed into, 10 px for containers, pills only for status and circles only for bands.
- **Do** put units inside number fields at the right edge and right-align the value.
- **Do** use the inline SVG symbol set (24 px viewBox, 1.8 px round strokes, 16 to 18 px rendered) for every icon.
- **Do** respect `prefers-reduced-motion`: transitions and animations off, the hold fill shown full.

### Don't:
- **Don't** add a second UI accent hue; the orange and teal graph series stay on the graph and its legend.
- **Don't** use green, amber or red for decoration or emphasis; they report DAC, send or validation state only.
- **Don't** set uppercase or letter-spaced labels, kickers or eyebrows; headings are sentence case and get their weight from 600 to 700.
- **Don't** hardcode hex colours in JS or component CSS.
- **Don't** use emoji or text glyphs as icons; legacy emoji profile icons map to SVG symbols.
- **Don't** give a write to the DAC a single-click button; it is a hold with a visible fill.
- **Don't** put a pop shadow on anything resting on the page, or use hard offset shadows.
