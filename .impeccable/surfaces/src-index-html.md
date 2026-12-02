---
version: 1
slug: "src-index-html"
primary_target: "src/index.html"
related_targets: []
---

# Surface: KurvaEQ app (src/index.html)

Mode: Operate. Audience: hobbyists and beginners, desktop Chrome/Edge and the Android WebView, equally.
Job: tune or pick a profile, put it on the DAC (verified), and bring the DAC's existing USER-slot profiles into the library.
Constraints: English UI; light, dark and system themes; single self-contained HTML; protocol code untouched except slot import; writes only on hold-to-send or rename.

## Direction contract

THESIS: One working screen like squig.link/Graphworks: graph on top, every band visible in an editable list below, the DAC as a status in the top bar. Refuses the old four-tab split where the editor, graph tools and the DAC lived on separate pages.
OWN-WORLD: Category standard. Neutral grey grounds (light: white surface on grey-50; dark: grey-950 ground, grey-900 surface), one blue accent for selection and the primary action, green/amber/red only for state. System UI sans, tabular numerals. Hairline-bordered panels, 8 px radii, standard inputs, selects and buttons.
STORY: Visitor sees the curve and its bands at once, edits by dragging or typing, sees device limits inline, connects the DAC from the top bar, holds Send and gets a verified result; imports the DAC's USER slots as profiles in one dialog.
FIRST VIEWPORT: Top bar (brand, DAC status button, theme menu). Desktop: library sidebar left (profiles, New, Import); main column: profile name row with undo/redo, graph (~45% height), band table (type, freq, gain, Q, on/off, remove) with Add band, preamp row, send bar pinned at the bottom with slot select and Hold to send. Mobile: library behind a top-bar button, same column order.
FORM: category standard (standing exit taken after two hands), references squig.link and Graphworks EQ; seed:f02c0521a61f04e1
FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
