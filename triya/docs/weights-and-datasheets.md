<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Weights, material take-off and datasheets (Plan-2 G)

Mass and geometry only: Triya does no code calculation of any kind (owner decision
2026-12-01). Everything here is read from the built bodies and the vessel document.

## 1. Weights and centres of gravity (`vessel.weights`, G.1)

Regenerate first: weights come from the measured bodies (`inspect.measure` volume × the
material's density, as `vessel.bom`), and each body's centre of mass is its centre of gravity.

| case | what it adds up |
|---|---|
| `empty` | every part built |
| `operating` | empty + insulation + the contents |
| `test` | empty + water (1000 kg/m³) filling the pressure envelope, less the metal inside it (internals, an exchanger's tubes and plates), plus the tubes' bores |
| `lifting` | empty less what is fitted after erection: fire-proofing, platforms, ladders, and `design_data.lifting.exclude`; `include` keeps a part |
| `bundle` | exchangers: what comes out when the bundle is pulled (a fixed-tubesheet unit: its bundle) |

Each case gives `weight_kg`, `handbook_kg` (the same sum with each part's handbook weight, the
BOM's `handbook_kg` column, where it has one), `delta_pct`, `cog_mm` (model coordinates),
`cog_axial_mm` (along the axis from the datum, the drawing's elevations), `cog_offset_mm` (across
the axis: x, y on a vertical vessel; y, z on a horizontal one) and `unplaced_kg` (weight without a
centre: parts not built).

- **Joined nozzles**: a joined nozzle's neck weighs its own metal, as when it is kept apart, and
  its pads what they add; both are centred at the middle of the neck outside the shell. Its host
  is the measured body less that: the hole in the shell is the shell's.
- **Contents** (`design_data.contents`): `[{name?, density_kg_m3, level_mm?, side?}]`, from the
  bottom up, each filling from the one below to its own level. A vertical vessel's level is from
  the datum; a horizontal vessel's is above the inside bottom of its largest shell (the liquid is
  the circle segments below the level, integrated along the axis). No level: full. Exchangers:
  `side: shell | tube`; the channels and bonnets are the tube side, with the tubes' bores; the
  shell and its cover the shell side, less the tubes and plates. Internals below a level displace
  liquid.
- **Insulation**: `global.insulation_thickness_mm` over the outside of the pressure envelope (the
  skirt is not insulated), at `global.insulation_density_kg_m3` (default 130 kg/m³, mineral wool
  with cladding); in the operating case only.
- **Liquid volumes** are integrated over the resolved inside profile (Simpson, 400 steps a
  station); flat covers and tubesheets are solid and hold none.
- `vessel.bom`'s totals are these cases (`empty_kg`, `operating_kg`, `test_kg`, `water_m3`, and
  `lifting_kg`, `bundle_kg`, `empty_cog_mm`); an `operating_weight_kg` in the design data still
  wins on the drawing.

Exit (G): every case of vessels A, B, C and the D2 column and drum is within 2 % of its handbook
sum (`tests/weights.rs`); an exchanger's sides add up to its test water (`triya-hx`
`exchanger_weights_and_sides`). Closed forms: a cylinder balances at its middle, layered liquids
weigh π·r²·h·ρ each and sit at their mid-heights, a half-full horizontal drum's liquid is 4r/3π
below the axis, the insulation 2π·(r + t/2)·t·L.

## 2. Material take-off (`vessel.mto`, `vessel.mto.export`, G.2)

The BOM's lines grouped by what they are cut from (`bom::Stock`, set where each part is made):

| group | listed by | amount |
|---|---|---|
| plates | material, thickness | m² net (the part's volume over its thickness: holes and openings off) |
| heads | type, ID, thickness, straight flange | pieces |
| pipe | material, NPS and schedule (or OD × wall) | m |
| tubes | OD × wall | m |
| flanges | NPS, class, type, facing, standard (body flanges: ID, OD × thickness, bolts) | pieces |
| studs, nuts | diameter × length; diameter | pieces |
| gaskets | description | pieces |
| bars, sections | diameter; section name | m |
| bulk | concrete, wire mesh | m³ |
| other | description | pieces |

Shells, cones, skirts and covers are plate of their thickness; a revolved ring with a
rectangular section is plate as thick as its thinner side. A half-pipe coil takes half its
developed length of pipe. Weights are the BOM's (a part not built at its handbook weight); the
total equals the BOM's measured weight when everything is built. Where an element has a plate
layout (D1.1), `shell_plates` lists its rings' cut plates (gross).

Export: CSV (default), JSON, or XLSX (`triya-vessel::xlsx`, a small Office Open XML writer over
the workspace's `zip`: one sheet `MTO`, and `Shell plates`); `path` writes a file (the browser's
`/downloads/<name>` becomes a download); XLSX needs a path.

## 3. Datasheet (`vessel.datasheet.export`, `vessel.datasheet.import`, G.3)

The whole vessel document as a sheet, and back, unchanged:

```
Triya vessel datasheet,triya.datasheet/1.0

[Vessel]
key,value
schema,triya.vessel/1.0
id,V-101
global.orientation,vertical
…
[Design data]
key,value
mawp_int.kpa,1000
…
[Elements]
id,kind,diameter_mm,thickness_mm,length_mm,…
E0,skirt,,10,,…
[Nozzles]
id,kind,host,axial.ref,axial.mm,angle_deg,service,nps,schedule,flange.class,…
N1,nozzle,E2,datum,600,0,Inlet,6,STD,150,…
[Attachments]
…
[Notes]
note
…
[Revisions]
rev,date,by,desc
```

- Cells: a number, `true`/`false`, text, or JSON for lists and objects. A field that only takes
  text is written as it is (`nps` `6`); text in a field that also takes numbers is quoted
  (`"150"`) so it reads back as text. The field types come from `vessel-schema.json`. An empty
  cell is a field left out.
- Formats: CSV, tab-separated (what Excel copies and pastes), JSON (`{datasheet, sections: [{name,
  header, rows}]}`), XLSX (export only: open it in Excel, edit, copy the cells back).
- Import: `text` (CSV or tabs, guessed), `sheet` (JSON datasheet or a vessel document) or `path`.
  With an `[Elements]` section the sheet is the whole vessel and replaces the design's (the next
  regeneration replaces the bodies); without one it changes the design's vessel: rows by `id`
  change the fields they give, a new `id` is added from its kind's defaults (as
  `vessel.attachment.add`). Text with no sections is a nozzle table; its headings may be another
  datasheet's (`Mark`, `Size`, `Rating`, `Elevation` (from the datum), `Orientation`,
  `Projection` (from the shell), `Inside projection`, `Service`, `Schedule`, `Host`, `Facing`,
  `Type`). `BW`, `weld end` or `none` as the rating or type is a nozzle without a flange. One undo step.

Exit: vessel A exported as CSV, TSV and JSON, imported into a new design and regenerated gives
the same bodies (by name and volume) and the same weight cases (`tests/weights.rs`); every
reference vessel round-trips to an equal document (nozzles first).

## 4. STEP per component (`vessel.export.step`, G.3)

`{dir, by?: component | part}` writes one STEP file a group through upstream's
`file.export_step {path, bodies}`: an exchanger's components (`<tag> front`, `shell`, `rear`,
`bundle`); a vessel without components by `shell` (elements, with joined nozzles), `nozzles`,
`supports`, `internals`, `outfit`; or one file per element or attachment (`by: part`). In the
browser `dir: "/downloads"` makes each file a download.

## 5. In the Vessel workspace

The commands are on the Vessel / Exchanger tab's INSPECT panel (import on CREATE). In the workspace
(`triya-ui`): the toolbar's **Export ▾** menu has BOM, material take-off (Excel, CSV), datasheet
(CSV, Excel), STEP per component (a folder on the desktop, downloads in the browser) and
*Import datasheet…*; **Tables ▾ → Weights and CoG** lists every case with its handbook delta
and centre (from the datum and across the axis), the test water, insulation and contents, with
the same exports.
