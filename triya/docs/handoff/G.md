# Handoff: Phase G (weights, take-off, datasheets)

Plan: `triya/PLAN-2.md` §10 G. Thread "Build Triya 2.0 phase G", 4 Dec 2026. User-facing
reference: `triya/docs/weights-and-datasheets.md`. Decisions and numbers are also in
`triya/PROGRESS.md` (Decisions 2026-12-04 "G …", Measurements). Mass and geometry only: Triya
does no code calculation (owner decision 2026-12-01).

## What was done
- **G.1 weights** (`triya-vessel/src/weights.rs`, `vessel.weights {items?}`): the BOM's
  collection now also keeps each item's centre of mass (from `inspect.measure`), its kind and
  what it is cut from. Cases: empty, operating (insulation over the pressure envelope plus
  `design_data.contents`, layered from the bottom up, Simpson-integrated over the resolved
  inside profile; horizontal vessels by circle segments), test (water net of internals, tubes and
  plates, plus the tubes' bores), lifting (less fire-proofing, platforms, ladders and
  `design_data.lifting.exclude`), bundle (exchangers). Each case has `weight_kg`, `handbook_kg`,
  `delta_pct`, `cog_mm`, `cog_axial_mm`, `cog_offset_mm`, `unplaced_kg`. `vessel.bom`'s totals
  are these cases (adds `lifting_kg`, `bundle_kg`, `empty_cog_mm`).
- New model fields: `global.insulation_density_kg_m3` (default 130), `design_data.contents`
  (`[{name?, density_kg_m3, level_mm?, side?}]`, at most 16), `design_data.lifting {exclude,
  include}`. Schema regenerated (`vessel-schema.json`), documented in `vessel-schema.md`.
- **Exchangers** (`triya-hx`): the bundle BOM lines carry a centre and stock; the BOM hook
  reports side volumes (tube bores to the tube side, tube and plate metal off the shell side), a
  bundle predicate (what comes out when the bundle is pulled) and each part's side
  (`assembly::side`). `exchanger_weights_and_sides`: sides add up to the test water within 0.5 %.
- **G.2 take-off** (`mto.rs`, `vessel.mto`, `vessel.mto.export {format: csv|json|xlsx, path?}`):
  grouped by `bom::Stock` (set where each part is made: `support::Part.stock`, `detail.rs`,
  elements in `weights::element_stock`). XLSX through Triya's own writer (`xlsx.rs`, sheets
  `MTO` and `Shell plates`); XLSX needs a path.
- **G.3 datasheet** (`datasheet.rs`): `vessel.datasheet.export {format: csv|tsv|json|xlsx,
  path?}`, `vessel.datasheet.import {text | sheet | path, format?}`. A sheet with `[Elements]`
  replaces the vessel; without, rows change fields by `id` and new ids are added from their
  kind's defaults; text with no sections is a nozzle table (another datasheet's headings work).
  One undo step; no regenerate (the workspace's auto regenerate follows).
- **STEP per component** (`step.rs`, `vessel.export.step {dir, by?: component|part}`) through
  upstream's `file.export_step`.
- **Workspace** (`triya-ui/src/vessel/`): the toolbar's *Export ▾* menu (BOM, take-off Excel
  and CSV, datasheet CSV and Excel, STEP per component, Import datasheet…), and *Tables ▾ →
  Weights and CoG* (`weights.rs`: the cases with handbook delta and centre, test water,
  insulation, contents, the same exports). File dialogs go through `pick_save`, `pick_open` and
  `pick_folder`; in the browser STEP files go to `/downloads`.

## Exit
`triya-vessel/tests/weights.rs` (in the fast gate, 89 s in debug): every case of vessels A, B, C,
the D2 column and drum within 2 % of its handbook sum (worst −0.39 %); closed forms (cylinder
centre, layered liquids, half-full drum 4r/3π, insulation); lifting; take-off adds up to the BOM;
vessel A exported as CSV, TSV and JSON and imported into a new design rebuilds the same bodies
and the same weight cases; a pasted nozzle table changes and adds nozzles in one undo step; STEP
files per group.

## Open items for the next phases
- **H:** the release notes can list the new commands; `vessel.ga` sheets still read the
  design's `operating_weight_kg` when given, else the BOM's operating case (which now includes
  insulation and contents).
- Datasheet XLSX is export only (import reads CSV, tab-separated text and JSON); reading XLSX
  would need an unzip-and-parse step (the `zip` crate is already in the workspace).
- `handbook_kg` is only as good as the BOM's handbook column: parts with no handbook weight use
  the measured one, so their delta is zero by construction.
