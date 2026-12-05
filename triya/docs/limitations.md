<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Limitations of Triya CAD 3D 0.2.0, with numbers

Measured on a 4-vCPU Linux machine (cloud container) unless noted; a desktop PC is usually
faster. Sources: `triya/PROGRESS.md` "Measurements", the phase handoffs in `triya/docs/handoff/`,
and the H.1 browser pass: headless Chromium with software rendering (SwiftShader), release
build served locally, 4 December 2026. The first four rows are from Phase C (before the sample
library); the samples below them carry more detail.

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
| What | Native (desktop) | Browser (Chrome) |
| --- | --- | --- |
| Vessel A (cone, 6 nozzles, 5 supports): shell only | 0.6 s | 2.4 s |
| Vessel A, nozzles as separate bodies | 7.0 s | 12.2 s |
| Vessel A, nozzles joined | 13.6 s (26.6 s with the hollow limpet coil, test profile) | 25.3 s |
| Vessel A, one nozzle moved (incremental), joined / separate | 5.3 s / 0.5 s | 8.5 s / 1.5 s |
| Sample `vessel-a` as shipped (47 bodies, hollow limpet coil), nozzles separate / joined | — / 29.3 s (test profile) | 39–43 s / 54–65 s |
| Sample `hx-aes`, exchanger AES 600-4000 with nozzles and saddles, bundle at envelope, separate / joined | — / 23.3 s (test profile) | 28–32 s / 36 s |
| GA set: vessel A (4 sheets) / AES 600-4000 (8 sheets), generate | 4.7 s / 23.3 s (test profile) | 11.2 s / 37.2 s |
| Full-detail bundle, AEL 1300-6000, 2,508 tubes | 1,468 s (GitHub runner) | not advised |

- **The browser holds its window while it regenerates.** The desktop app regenerates in the
  background with a progress bar; in the browser the work runs on the window thread after a
  1.2 s pause (upstream's compute worker cannot hand an evaluated model back yet; proposal 5 in
  `triya/docs/upstream-proposals.md`). Untick *Join nozzles* for a quicker look.
- **Start-up takes about 10 s** in the browser even from a local server (the WebAssembly is
  183 MiB unpacked and is compiled at each start; 9.2–12.4 s measured).
- **First load downloads 43 MB** (the WebAssembly, brotli); later starts come from the
  browser's copy and work offline.

## Geometry
- **Curved fillets**: knuckles and crowns are exact profile arcs; welds are drawn on the sheet,
  not modelled (a neck-to-shell fillet works on the kernel but is not emitted).
- A nozzle whose boolean fails or measures wrong (more than 2 % off its reference volume) is
  kept as a separate body and flagged (`flags.boolean_failed`); the regeneration never fails as
  a whole. Every sample joins every nozzle (`triya-hx/src/sample_tests.rs`).
- Tube-plate holes are not drilled above 800 holes a plate by default (946 holes take 16 s a
  plate, 1,964 take 55 s); tubesheets are always drilled.
- Floating-head pass partitions of 4+ pass P/S/T heads are reported, not built. A kettle stands
  on one saddle (supports past an eccentric cone are refused). Stacked units' connecting pieces
  are not modelled. Jacket connections are not modelled.
- 2:1 heads' handbook weight is ~3 % light against the measured solid; the BOM shows both.

## Drawings
- DXF dimensions are exploded into lines and text (no DIMENSION entities); upstream's export
  outlines all text in PDF and PNG.
- Generic hidden-line views of arbitrary parts are not generated; the GA is laid out from the
  vessel model.

## Data and files
- The vessel model rides in the design's plugin data; a plain-JSON save needs
  `vessel.storage {"to": "metadata"}` first (at most 4 chunks, about 240 KiB).
- Private tables are at most 60 KiB a design. Datasheet import reads CSV, tab-separated text
  and JSON, not XLSX (export writes XLSX).
- UI strings are English only.
