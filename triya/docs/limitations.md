<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Limitations of Triya Solid 0.4.0-beta, with numbers

The short list is in the app (*Help ▸ About ▸ Known limits*). Browser times are measured with
`triya/ci/browser-times.js` on the release build: headless Chromium with software graphics on a
4-core Linux machine, 1 January 2027. A desktop PC with a graphics card is usually faster. Sources of the
other numbers: `triya/PROGRESS.md` "Measurements" and the handoffs in `triya/docs/handoff/`.

## What Triya does not do
- **No code calculations**, now or later: no thickness, MAWP, reinforcement, wind, seismic,
  TEMA mechanical design or thermal sizing, and no compliance verdicts. Derived defaults (a
  tie-rod count for a shell size, a baffle spacing) are typical proportions, labelled "derived
  defaults, not a code check".
- **No proprietary standard tables.** EIL and other company or paid standards are not shipped
  and never will be; import your own (`vessel.import_tables`, `triya/docs/standards-library.md`).
  Shipped rows say where they came from and whether two public sources agree; check them against
  the current edition before use.
- Not in scope: hairpin, double-pipe, air-cooled and plate exchangers, piping beyond the nozzle
  flange, API 650 storage tanks, FEA and meshing, drawings of arbitrary parts.

## Speed
| What | In the browser |
| --- | --- |
| Sample `vessel-a` (cone, 6 nozzles, 5 supports, limpet coil), shell only | 5.1 s |
| … nozzles as separate bodies | 13.9 s |
| … nozzles joined | 23.6 s |
| … one nozzle moved, separate / joined | 2.1 s / 3.6 s |
| Sample `hx-aes` (exchanger AES 600-4000, bundle at envelope), separate / joined | 19.7 s / 20.9 s |
| … first build at full detail (all 426 tubes; measured 31 December 2026) | 53 s |
| Sample `nozzles` (14 nozzles of every kind), joined / its drawing set | 34.5 s / 63.7 s |
| Drawing set: `vessel-a` (4 sheets) / `hx-aes` (8 sheets) | 20.9 s / 44.9 s |

These are the times the workspace shows. The first regeneration after opening the app also starts the
background worker.

The desktop app and the command line are faster: `vessel-a` regenerates with joined nozzles in 8.1 s
and `hx-aes` in 7.8 s in a development build on the same kind of machine (22 December 2026). A
full-detail bundle of 2,508 tubes (AEL 1300-6000) takes about 1.5 minutes there and is not advised in
the browser.

- **A vessel regenerates in the background**, in the browser too: orbit the model and edit the vessel
  meanwhile. Vessel edits are kept and built next. An undo, a change to something else in the design
  or a switch to another design stops the regeneration: click *Regenerate* when you are done. The
  page still stands still for about 2 s when a large model first appears and for up to 0.7 s when a
  result is taken in.
- **A drawing set is made on the page's own thread**: the browser tab stands still for the times in the
  table, and again while its PDF or DXF is written. The app says so on a card that stays on the screen until it is
  done.
- **The first visit downloads 66.3 MB** (the app, compressed; 272 MB unpacked), about 14 s on a
  50 Mbit/s line until the app shows. Later visits start from the browser's copy, also offline, in
  about 5 s.

## Geometry
- **Weld beads are for display only** (ADR-0009): not in weights, the parts list, STEP or the drawings,
  and they can't be picked. Their thickness is for the picture and is not a weld size. They are drawn
  round joined nozzles and their pads and along the shell seams. There are none for welds inside the
  vessel, flange-to-neck welds, supports, welded flat covers, nozzles kept as separate bodies and the
  copies of stacked exchanger units. After an edit the changed parts' beads go until the vessel is
  regenerated.
- **The Checks page compares attachments with each other and with weld seams**, and a nozzle's outer end
  (flange, bolts, cover or weld end) with the vessel's walls and body flanges. It leaves limpet coils
  out: look yourself at nozzles where a coil passes.
- A nozzle whose boolean fails or measures wrong (more than 2 % off its reference volume) is
  kept as a separate body and flagged (`flags.boolean_failed`); the regeneration never fails as
  a whole. Every sample joins every nozzle (`triya-hx/src/sample_tests.rs`).
- **Nozzle details are geometry, not design**: a weld bevel, a pad's gap and its tell-tale hole take the
  usual shop sizes (37.5° and 1.6 mm, 3 mm, 11 mm) and nothing checks them against a code. The hole is
  drilled plain, with no thread. A 3 mm gap between a pad's halves is where their weld goes; the weld
  itself is not drawn.
- **Elbows, nozzles on nozzles and elliptical manways**: a nozzle turns once, and nothing sits on the elbow itself.
  A nozzle on a nozzle carries no more nozzles. The sleeve in the skirt follows a run that leaves square to the
  skirt. The welds at the elbow's ends have no beads. An elliptical manway's yokes, studs and gasket are typical
  proportions of its opening, not a design.
- The section picture under a nozzle's fields cuts through the bolt holes wherever they are, and leaves
  out a manway's davit or hinge, a vortex breaker, the welds, and an internal pipe past its first
  straight run. The model and the detail sheet have the davit, hinge, breaker and whole pipe. A long run
  past an elbow is drawn shorter, between break lines.
- *Level flange faces* works on the nozzles that run along the vessel's axis on one head; couplings and
  weldolets keep their table's length.
- Baffle and support plate holes are not drilled above 3,000 holes a plate by default (2,500 take
  about 18 s a plate); tubesheets are always drilled.
- Floating-head pass partitions of 4+ pass P/S/T heads are reported, not built. A kettle stands
  on one saddle (supports past an eccentric cone are refused). Stacked units' connecting pieces
  are not modelled. Jacket connections are not modelled.
- 2:1 heads' handbook weight is ~3 % light against the measured solid; the BOM shows both.

## Drawings
- DXF dimensions are exploded into lines and text (no DIMENSION entities).
- On the GA sheet the seam line between two courses of the same diameter has gaps.
- The setting plan dimensions round anchor bolt holes only: a sliding saddle's slots and the spacing
  to that saddle are not dimensioned.
- Generic hidden-line views of arbitrary parts are not generated; the GA is laid out from the
  vessel model.

## Data and files
- In Chrome, Edge and Opera *Save* writes a file on your computer. Firefox and Safari cannot, so a
  saved design stays in the browser's own storage, where clearing the site's data deletes it: *File ▸
  Download design* gives you a file.
- The vessel model rides in the design's plugin data; a plain-JSON save needs
  `vessel.storage {"to": "metadata"}` first (at most 4 chunks, about 240 KiB).
- The browser does not open FreeCAD (`.FCStd`), Rhino (`.3dm`), Creo (`.prt`, `.asm`) or OpenUSD (`.usd*`) files, nor write
  OpenUSD; the desktop app, the command line and MCP do. STEP, IGES, STL, OBJ, 3MF, PLY, GLB, DXF and
  SVG work in both. Save such a part as STEP to bring it to the browser.
- Private tables are at most 60 KiB a design. Datasheet import reads CSV, tab-separated text
  and JSON, not XLSX (export writes XLSX).
- UI strings are English only.
