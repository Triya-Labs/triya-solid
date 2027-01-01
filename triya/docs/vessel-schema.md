# `triya.vessel/1.0` — vessel document schema

The vessel document is the source of truth for the vessel module (ADR-0003). It is a compact JSON
object; `triya-vessel::model` holds the serde structs (every kind and field below, T2.1) and
generates `triya/crates/triya-vessel/vessel-schema.json` (`schemars`); the test
`schema_file_is_current` fails CI when the file is stale (`TRIYA_BLESS=1 cargo test -p triya-vessel
schema_file_is_current` rewrites it). Units: **mm, degrees, kg** in the document; converted to
mm/radians at the engine boundary. Unknown **top-level** fields are preserved
(`#[serde(flatten)]`) for forward compatibility, and `extra` is free-form (both together ≤ 16 KiB);
inside elements and attachments unknown fields are dropped (their `kind` is a flattened tag, and
serde cannot flatten a second map beside it). Reference documents:
`triya/crates/triya-vessel/tests/reference/` (`vessel-a/b/c.json` per `beta-dod.md` §B, plus
`every-kind.json` covering the kinds A–C leave out).

Validation caps: ≤ 200 elements, ≤ 500 attachments, lengths finite and ≤ 1 km, counts 1 … 1000,
ids ≤ 64 characters and unique across elements and attachments, text ≤ 4 KiB. A cone states
both ends and no `diameter_mm`; a body flange takes exactly one of `flange_ref` / `explicit`; a
limpet coil exactly one of `turns` / `end_axial_mm`; `left_tl` is the datum of horizontal
vessels and only of them.

## 0. Versions (Plan-2 B.1)
- **1.0** (Triya 2.0) adds, all optional: `mark` on every element and attachment (the
  drawing's tag, such as `N1` or `M2`; unique among elements and among attachments, ≤ 64
  characters; the `id` stays the stable key), `units` (`{"display": "mm" | "inch"}`, display
  only: the document stays in mm), `template` (`{"id", "version"}` of the template the vessel
  was started from, `vessel.template.new`) and `exchanger` (the TEMA shell-and-tube block,
  empty in Phase B: `{"designation": "BEM", …}`, any further fields kept as they are, ≤ 512 KiB;
  Phase E fills it).
- **0.1** (the beta) documents open everywhere a document is read: `VesselDoc::from_value`
  migrates them (only the tag changes, every 0.1 field means the same in 1.0) and
  `vessel.inspect` reports `storage.migrated_from: "triya.vessel/0.1"` until the vessel is next
  stored, which writes 1.0. A `triya.vessel/` tag other than 0.1 and 1.0 is refused as "made by
  a newer Triya".
- Templates: `vertical-skirt`, `vertical-legs`, `horizontal-saddles`, `column`
  (`triya-vessel/templates/*.json`) and `jacketed-reactor`, `knock-out-drum`, `air-receiver`,
  `storage-on-lugs` (the samples of those names); `vessel.template.list` lists them and
  `vessel.template.new` starts a vessel from one, resized to `diameter_mm` / `length_mm` when
  given, and records it in `template`.
- Samples (`triya-vessel/samples/*.json`, Plan-2 H.2): eleven vessels and eight exchangers,
  finished documents in this schema; `vessel.sample.list` lists them and `vessel.sample.open
  {id, replace?, shell?}` opens one as it is.

## 1. Top level
```jsonc
{
  "schema": "triya.vessel/1.0",
  "id": "V-101",                      // vessel tag; prefixes all generated parameter names
  "title": "Knock-out drum",
  "global": { … },                    // §2
  "elements": [ … ],                  // §3, ordered bottom→top (vertical) or left→right (horizontal)
  "attachments": [ … ],               // §4 nozzles, supports, details
  "design_data": { … },               // §5 drawing/BOM data only; no code calculations
  "notes": ["…"],
  "revisions": [{ "rev": "0", "date": "2026-11-08", "by": "SSP", "desc": "Issued for beta" }],
  "extra": { }                        // free-form, preserved
}
```

## 2. `global`
| field | type | values / default | meaning |
|---|---|---|---|
| `orientation` | enum | `vertical` (default) · `horizontal` | vertical: axis +Z, stack bottom→top; horizontal: axis +X, stack left→right |
| `datum` | enum | `bottom_tl` (default) · `bottom_seam` · `skirt_base` · `plant_elevation` · `left_tl` (horizontal) | the 0.0 of all `axial` references and of drawing dimensions |
| `plant_elevation_mm` | number | 0 | elevation of the datum above plant grade (drawing only) |
| `diameter_basis` | enum | `inside` (default) · `outside` | how `diameter_mm` on elements is read |
| `angle_zero` | enum | `plant_north` (default) · `plus_x` · `plus_y` | what 0° means on the plan view |
| `angle_sense` | enum | `clockwise_from_above` (default) · `counterclockwise_from_above` | configurable (PV Elite-style setting); shown in the UI header |
| `default_material` | string | `"SA-516 Gr.70"` | the vessel's plate: shells, heads, skirt, pads and every part with no better answer |
| `materials` | object | `{}` | the other forms, each optional: `{pipe, forging, fitting, bolting, nut, tube, structural}`; one left out is what usually goes with the plate (`triya-stdlib/data/materials.json` `companions`: SA-106 Gr.B, SA-105, SA-234 WPB, SA-193 Gr.B7, SA-194 Gr.2H, SA-179 and SA-36 beside SA-516 Gr.70). A plate the library does not know stands for every form but bolting |
| `corrosion_allowance_mm` | number | 0 | drawing note only in the beta |
| `insulation_thickness_mm` | number | 0 | nozzle projection reference when `projection.from = insulation`; weighed in the operating weight (Plan-2 G.1) |
| `insulation_density_kg_m3` | number? | 130 | the insulation's density for the operating weight (mineral wool with cladding) |
| `show_welds` | bool | `true` (saved only when `false`) | draw weld beads at the nozzle and shell joints of the 3D model; display only, their drawn size is not a weld size (ADR-0009) |

## 3. `elements[]` — the axisymmetric stack
Common fields: `id` (e.g. `"E1"`), `kind`, `thickness_mm`, `material?`, `description?`,
`diameter_mm?` (inherited from the previous element when omitted; inheritance stops at a cone,
which must state both ends), `plates?` on cylinders, cones and skirts (Plan-2 D1.1: `{plate_width_mm?,
long_seams? (1 … 12, default 1), first_seam_deg (0), stagger_deg? (default 180° / long_seams)}`:
rings `plate_width_mm` wide from the element's start, the last taking the rest; `vessel.check`
checks nozzles against their ring and longitudinal seams, `vessel.bom` lists the plates).

| `kind` | specific fields | geometry (profile revolved 360° about the axis) |
|---|---|---|
| `skirt` | `height_mm` (from the underside of the base ring to the skirt's top), `base_ring {od_mm, id_mm, thickness_mm}`, `top_offset_mm?` (distance below the bottom tangent line where the skirt meets the head, default 0 → attaches at TL); first element only; without `diameter_mm` its OD is the bottom head's OD; `diameter_base_mm?` flares it (Plan-2 D2.1) | cylinder + base annulus |
| `cylinder` | `length_mm` | rectangle (ID and OD lines) |
| `head` | `preset` (§3.1), `ratio?` (only with `ellipsoidal`: 1 … 4), `straight_flange_mm` (default per preset: ≥ 3t), `crown_radius_mm?`, `knuckle_radius_mm?` (override), `orientation` = `up`·`down` (auto from position) | SF line → knuckle arc → crown arc, inside and outside curves |
| `cone` | `length_mm` (axial), `diameter_small_mm`, `diameter_large_mm`, `knuckle_large_mm?`, `knuckle_small_mm?` (toriconical when > 0; both may be given), `eccentric? {flat_side_deg}` (D1.2: no knuckles; the side at that azimuth stays straight and everything after the cone sits on the shifted axis). First or last with `diameter_small_mm: 0`: a **conical head** (apex inside on the axis) | trapezoid ± knuckle arcs; warning when half-apex > 30°; eccentric: a loft of two annuli |
| `flat_cover` | `thickness_mm` (plate), `bolted: bool` (bolted: the OD and drilling of the body flange next to it) | revolved rectangle (+ bolt holes) |
| `body_flange` | `flange_ref {standard, nps_or_dn, class, type}` or explicit `{od_mm, bolt_circle_mm, bolt_count, bolt_hole_mm, thickness_mm, hub_od_mm, hub_len_mm}`, `gasket_gap_mm` (0), `gasket? {kind: spiral_wound·flat, …}` (in the gap toward the next element; its thickness is the gap), `bolting? {stud_dia_mm?, nuts (true)}` (studs through this flange and the next element) | WN profile revolved + bolt holes (circular pattern, extrude cut); gasket, studs and nuts as the detail `<id>#detail`. A facing pair is inserted into a cylinder with `vessel.flange_pair.insert` |

### 3.1 Head presets (`preset`)
| preset | definition (D = inside diameter unless `diameter_basis = outside`) | depth (inside, excl. SF) |
|---|---|---|
| `asme_fd` | torispherical, L = D, r = 0.06·D (min 3t) | h = L − √[(L−r)² − (D/2−r)²] (≈ 0.1693·D) |
| `ellipsoidal_2_1` | true semi-ellipse a = D/2, b = D/4 | D/4 |
| `ellipsoidal_2_1_ug32_approx` | torispherical L = 0.9·D, r = 0.17·D | same formula |
| `kloepper_din28011` | L = Da, r = 0.1·Da (Da = outside) | exact geometry; DIN's fit h2 = 0.1935·Da − 0.455·s (Da 1000/s 10: 188.95 vs exact 188.89); h1 ≥ 3.5·s |
| `korbbogen_din28013` | L = 0.8·Da, r = 0.154·Da | exact geometry; DIN's fit h2 = 0.255·Da − 0.635·s (248.65 vs exact 248.26); h1 ≥ 3·s |
| `torispherical_80_10` | L = 0.8·D, r = 0.10·D | formula |
| `hemispherical` | sphere R = D/2 | D/2 |
| `custom_torispherical` | explicit `crown_radius_mm`, `knuckle_radius_mm` | formula |
| `ellipsoidal` (D1.2) | true semi-ellipse a = D/2, b = D/(2·`ratio`) | D/(2·ratio) |

Inside curve: SF of length `straight_flange_mm` at radius D/2; knuckle arc centre
(D/2 − r, z_sf), radius r; crown arc centre on the axis, tangent to the knuckle (the evaluator
computes both centres and the tangency point; tests cover the DIN worked examples within 0.5 mm
and state which convention — exact geometry — is used). Outside curve: same construction with
D + 2t, r + t, L + t.

### 3.2 Resolution (`triya-vessel::eval`, T2.2)
Stations run in document order; a head's station spans its seam to the inside of its crown, with
the tangent line (TL) where the straight flange meets the knuckle (bottom head: `z_to − SF`; top
head: `z_from + SF`). Datums: `bottom_tl`/`left_tl` = bottom (left) TL, `bottom_seam` = end of the
bottom head's straight flange, `skirt_base` = underside of the base ring, `plant_elevation` =
grade with the bottom TL at `plant_elevation_mm`. A cone's end nearer the inherited diameter comes
first and the next element inherits its far end; a near-end mismatch > 0.5 mm and a half-apex
angle > 30° (measured along the knuckle-tangent line) are warnings. Cone knuckles are inside radii;
a small-end knuckle must exceed the wall thickness. ASME F&D's knuckle is `max(0.06 D, 3 t)`;
default straight flanges are 3.5 s (Klöpper) and 3 t (others).

## 4. `attachments[]`
Common fields:
```jsonc
{
  "id": "N1", "kind": "nozzle", "host": "E3",
  "axial": { "ref": "datum" | "host_from", "mm": 1250 },     // along the vessel axis
  "angle_deg": 90,                                           // azimuth per global.angle_zero/sense
  "frame": { "type": "radial" },                             // §4.1
  "standard_ref": { "org": "EIL", "number": "7-12-0013", "rev": "6" },  // optional
  "size_key": "NPS4-150-wn",                                 // optional, keys into a TableSet
  "material": "SA-106 Gr.B",
  "flags": { "boolean_failed": false, "unverified_table": false }   // set by the generator
}
```
`axial.ref = datum` keeps the elevation fixed when elements are re-stacked (COMPRESS-like);
`host_from` keeps it relative to the host's start node (PV Elite-like). The UI offers both.

### 4.1 `frame.type`
| type | extra fields | meaning |
|---|---|---|
| `radial` | — | axis through the vessel axis, perpendicular to it |
| `square_to_wall` | — | square to the outside surface at the elevation: on a cone, to its slant (on a cylinder: radial) |
| `hillside` | `offset_mm` (negative: the other side) | axis parallel to a radial, offset laterally |
| `tangential` | `offset_mm` (default = R − neck_r) | axis offset so the neck OD is flush with the shell |
| `tilted` | `tilt_deg` | radial rotated about the circumferential tangent |
| `parallel_to_axis` | `radius_mm` | on heads: axis parallel to the vessel axis at radius `radius_mm` |
| `head_radial_at_r` | `radius_mm` | on heads: normal to the head surface at radius `radius_mm` |

How the frames are read (T3.3, `triya-vessel/src/nozzle.rs`):
- Azimuth: vertical vessels have 0° at plant north (+Y; `plus_x`: +X), clockwise looking down,
  so 90° is +X. Horizontal vessels have 0° at the top (+Z; `plus_y`: +Y), clockwise looking from
  the left end, so 90° is −Y. `counterclockwise_from_above` reverses both.
- `hillside`/`tangential` offsets run along the circumferential tangent `axis × radial`.
- `tilted` turns the radial about the tangent through the point where the axis meets the shell's
  outside at the elevation; positive tilt points toward +axis.
- `lean: { "tilt_deg": 30, "side_deg": -20 }` (on the nozzle, beside `frame`; optional, up to 80
  each way) turns any of these about the point where the frame's axis leaves the host's outside.
  `tilt_deg` runs along the vessel, positive toward +axis; on a head it runs away from the
  vessel's axis, down the dish. `side_deg` runs round the vessel, positive to the side of a
  positive `offset_mm`. Each is the angle the view square to it shows, so both can be read off a
  drawing. A `tilted` frame's own tilt adds to `tilt_deg`. `projection.from = cl` then starts where
  the axis comes nearest the vessel's (on a head: where its frame says).
- A nozzle whose neck would run into the wall beside its opening is refused, with the reason.
- Head frames ignore `axial`. `head_radial_at_r` is normal to the head's outside surface at
  `radius_mm` from the axis.
- `projection.from = cl` is measured along the nozzle axis from the vessel centreline (cylinder
  frames) or from the head's tangent-line plane (head frames). `od` is measured from where the
  axis leaves the host's outside surface: the usual one, and what a new nozzle gets when
  `projection` is left out: 200 mm below NPS 20, 250 mm from NPS 20 up.
- Hosts: cylinders and cones (eccentric ones too) take the shell frames; heads and flat covers
  that close an end take the head frames; a cone that closes an end takes both. A nozzle moved
  between a shell and a head gets the frame its new host starts with.
- `set_in` and `set_on` build the same joined solid (host + neck outside it − bore); the weld
  details differ only on the drawing. The neck ends flush with the host's inside surface all
  round, whatever the host's shape. `inside_projection_mm` (set-in only; 0 or left out: flush)
  cuts it square at that distance inside where the axis meets the inside surface; where the
  host curves away further than that, the neck still ends at the wall there.
- `flange: null` (or left out) is a weld end: the pipe's end is at `projection`, for the piping
  to be welded to.
- A pad follows its host's outside surface, on every host.
- `neck_type: rolled`: a neck rolled from plate, `neck_thk_mm` thick, with its own `neck_od_mm` or
  `bore_mm` (one of them). `nps` is then only its nominal size: the size its flange is looked up by,
  and a weld neck's weld end is turned to the neck. The parts list shows the neck as plate.
- `neck_type: hub` with `hub {thk_mm, height_mm, bevel_deg = 30}`: pipe with a reinforcing hub at the
  shell. The neck is `thk_mm` thick through the wall and `height_mm` beyond the host's outside, then
  tapers to the pipe at `bevel_deg` to the axis; the bore stays the pipe's. The hub and its taper
  must end before the flange.
- `outside_elbow {turn, azimuth_deg, angle_deg = 90, short_radius, radius_mm?, run_mm}`: the nozzle turns
  outside the vessel. `projection` is then to the corner, where the two centrelines meet, and `run_mm`
  from there to the flange face or weld end. `turn` is `down`, `up`, `clockwise`, `counterclockwise`,
  `toward_start`, `toward_end` or, for a nozzle along the vessel's axis, `azimuth` with `azimuth_deg`.
  The centreline radius is 1.5 times the nominal size (once with `short_radius`), or `radius_mm`. Pipe,
  rolled and hub necks only. The elbow and the run are bodies of their own (`Vessel <id> elbow
  outside`, `Vessel <id> run`). A `skirt_opening` with `nozzle: <id>` stands where the run crosses the
  skirt and follows it; the run must leave square to the skirt's axis.
- **A nozzle on a nozzle**: `host` names a nozzle. `axial` is `host_from`, along that nozzle's straight pipe from
  the outside of its host (from the end of its elbow, when it has one), and `angle_deg` turns about it: 0° is up,
  or plant north (the vessel's right end) for an upright pipe. Frames as on a shell. One level: a nozzle
  on a nozzle carries no more. Not on hub, studding, fitting or elliptical necks, nor on the elbow itself.
  Deleting, copying or mirroring a nozzle takes those on it along.
- `oval {long_mm, short_mm, long_axis: around|along, cover_thk_mm = 20}` with `neck_type: rolled` and
  `neck_thk_mm`: an elliptical neck by its clear opening. Its pad follows it at the same width all round. `manway
  {}` gives it a cover inside: plate, flat gasket (6 mm), two yokes with their studs and nuts. The cover seats on
  the neck's inner end, so `inside_projection_mm` must bring that end clear of the wall all round
  (`vessel.attachment.add` picks it). No flange, fitting, elbow or internals. The outline of the neck, the pad and the
  cover is an ellipse whose half axes differ by the same amount as the opening's.
- `materials {neck, flange, pad, cover}` name a part's material where it is not the attachment's
  `material`. That one is for the whole nozzle, each part in its own form (`SA-312 TP316L` gives an SA-182 F316L
  flange and an SA-240 316L pad); without it a part has the vessel's material of its form: pipe necks `pipe`, forged
  and hub necks, couplings, flanges and blinds `forging`, elbows `fitting`, rolled and elliptical necks and pads the
  plate. A neck forged with its flange has the flange's.

- Flanges (T3.4) are their own body (`Vessel <id> flange`), the B16.5/B16.47 row's section
  revolved about the nozzle axis with its bolt holes (straddling the centrelines). `projection`
  ends at the gasket face: the top of the raised face (RF; RTJ is modelled as RF, no groove) or
  the flat face (FF). The neck ends at a weld neck's weld end, one wall inside a slip-on
  (or lap-joint/socket-weld) ring face, or at a blind's back. LWN uses the WN row in the beta.
  `type: th` is a threaded flange (the thread is not modelled: its bore is the pipe's OD).
  `type: studding` is a studding outlet: a round pad as wide as the flange, forged with the nozzle,
  its holes tapped 1.5 stud diameters deep with half a diameter of metal behind; no neck, so no
  `neck_type`. Its stud length is worked out for the mating flange of the same row.
- `flange.standard: EN1092-1` with `class` = the PN number (6, 10, 16, 25, 40, 63, 100), types `wn`,
  `so`, `th`, `blind` (and `lwn`, `studding` from the weld-neck row). `nps` may be written `DN100`.
- `flange.standard: custom` takes no table but `dims {od_mm, bolt_circle_mm, bolt_count,
  bolt_hole_mm, thickness_mm, hub_od_mm?, hub_len_mm?, rf_d_mm?, rf_h_mm?, bore_mm?, bolt_dia_mm?}`:
  without a hub it is a plate ring; `class` is then only a label and may be left out.
  A manway's `davit` is a reference for the drawing and BOM; no davit geometry in the beta.

### 4.1a Supports and details (Phase 4, `triya-vessel/src/support.rs`)
Every support or detail is built from separate bodies, one per plate, pipe or ring, named
`Vessel <id> <part>` (`Vessel S1 web`, `Vessel S1 rib 2a`, `Vessel S1 wear plate`). They touch the
shell's outside surface (or a wear plate's) and never overlap it or each other; nothing is joined
to the shell (welds are drawn on the sheet). Each body's measured volume is checked against its
closed form (0.5 %); a part the kernel cannot build is left out with a warning and
`flags.boolean_failed`, and the rest of the regeneration goes on. `vessel.regenerate` reports
`supports: [{id, kind, built: built|partly|none, parts: [{name, what, expected_mm3, measured_mm3}]}]`;
`vessel.inspect` lists each support's parts and volumes. Parameters: `V<vessel>_<id>_<field>`.

- `saddle` (T4.1): on a cylinder of a horizontal vessel, centred at `axial`; always under the
  vessel (−Z), `angle_deg` is not used. `height_mm` runs from the base plate's underside to the
  shell's bottom (outside). Contact radius = shell OD/2 (+ wear plate thickness); horns at
  ±`contact_angle_deg`/2 from the bottom. Parts: the web (across the vessel, `web_thk_mm`, from
  the base plate up to the contact arc between the horns); `rib_count` ribs along the axis,
  horn to horn (one rib: at the bottom), `width_mm` long, each in two halves either side of the
  web (`rib Na`, `rib Nb`), up to the contact arc at the rib face nearer the bottom; the base
  plate (`len_mm` across, `wid_mm` along the axis) with `anchor_bolts.count` holes of bolt
  diameter + 6 mm in a row across, midway between the web and the plate's +axis edge; the wear
  plate (a cylinder sector on the shell, inside radius = shell OD/2, `width_mm` along the axis,
  `angle_deg` about the bottom). Two saddles are two attachments (`axial` from `left_tl`).
- `leg` (T4.2): vertical vessels; `count` legs evenly from `start_angle_deg` (or `angle_deg` when
  that is 0). `section.pipe` from B36.10 (a tube, bored); `section.angle` read from its size
  (`ISA 100x100x10` → 100 × 100 × 10), heel toward the vessel at the shell OD, flanges at ±45°
  from the radial; `section.channel {size}` takes a channel from upstream's frame sizes
  (`RSC 152x76`, `PFC 150x75`), its web against the shell and flanges outward;
  `section.beam {height_mm, width_mm, web_mm, flange_mm, root_radius_mm?}` is an H-beam by its
  dimensions (upstream has no named H sizes; root radius by default the web, as upstream's
  I-beam), one flange on the shell (Plan-2 D2.2). `pad
  {width_mm, length_mm, thk_mm}` puts a shell sector under each shell leg (`width_mm` round,
  `length_mm` down from the leg's top); `bracing {style: x·single, rod_dia_mm, top_mm?,
  bottom_mm?}` runs round rods between neighbouring legs, from `top_mm` below their tops to
  `bottom_mm` above their feet (15 % of the leg each by default). Bodies `… leg <n> pad`,
  `… brace <n>a|b`.
  `attach: shell`: the leg's top at `axial`, a pipe tangent to the shell's outside;
  `attach: head` (host = a head): the leg's outer face on the head's inside radius, its top square
  at the head's outside under the leg's inner edge (a head-moulded top builds — the pipe cut by
  the crown's sphere — but took the kernel ~70 s a leg, so it is drawn on the sheet instead).
  `length_mm` runs down from the top; `base_plate` is centred under each leg, its edges along the
  radial and the tangent. Bodies `Vessel <id> leg <n>`, `… leg <n> base plate`.
- `bracket` (T4.2): vertical vessels; `count` brackets evenly from `angle_deg`, `axial` = the top
  of the top plate. Top plate `len_mm` out from the shell OD × `wid_mm` across; two gussets under
  it flush with its sides, `width_mm` out at the top, `height_mm` down, narrowing to the bottom
  plate's `wid_mm` (a triangle without one); bottom plate `wid_mm` out × `len_mm` across under the
  gussets; `bolt_holes` in the top plate, outboard of the gussets when the plate overhangs them
  by a hole + 10 mm, else between them. Bodies `Vessel <id> <n> gusset a|b`, `… top plate`,
  `… bottom plate`. `pad {thk_mm, margin_mm?}` (Plan-2 D2.3) puts a shell sector behind each
  bracket, `margin_mm` (25) past it all round; the bracket stands on the pad. Body `… <n> pad`.
- `anchor_chair` (T4.2): on a skirt with a base ring; `count` chairs evenly from `angle_deg` on
  the base ring's top: two gussets `gusset_thk_mm` at ±(`width_mm` − gusset)/2 from the skirt OD
  to the ring OD, a top plate `top_plate_thk_mm` at `height_mm` above the ring with a hole of
  `bolt_dia_mm` + 6 on the bolt circle midway between the skirt OD and the ring OD.
  `style: ring` (Plan-2 D2.1, the double base ring): one 360° top ring instead of the chairs'
  top plates, with a hole per chair. Body `… top ring`.
- `stiffening_ring` (T4.3): a full ring on a cylinder at `axial`, outside (default) or `inside:
  true`; `section.bar {height_mm, thk_mm}` (radial height × axial thickness) or
  `section.angle {size}` (`ISA 75x75x8`: one leg against the shell, the other radial) or
  `section.tee {web_height_mm, web_thk_mm, flange_width_mm, flange_thk_mm}` (a ring girder: the
  web radial on the shell, the flange at its outer edge; Plan-2 D2.3). Body `Vessel <id> ring`.
- `insulation_ring` (T4.3): a flat ring `width_mm` × `thk_mm` on the outside; `segments` only
  goes into the description (the segments are drawn on the sheet). Body `Vessel <id> ring`.
- `clip` (T4.3): `count` radial plates `len_mm` (axial) × `wid_mm` (radial) × `thk_mm`, evenly
  from `angle_deg`; `purpose` names them. Bodies `Vessel <id> clip <n>`.
- `lifting_lug` (T4.3): `longitudinal` (plate in the axial–radial plane), `circumferential`
  (plate across the axis), `tailing` (built as longitudinal, with a warning), each with its
  `hole_dia_mm` hole at mid-length, half-height; `trunnion`: a rod Ø `len_mm` × (`height_mm` −
  `thk_mm`) plus an end disc Ø `len_mm` + 2·`thk_mm` × `thk_mm`; with `trunnion_pipe {nps,
  schedule}` (Plan-2 D2.3) the stub is that pipe (hollow, OD from the tables) and the disc is the
  pipe's OD + 2·`thk_mm`. An optional `pad` is a shell
  sector `width_mm` wide and long, `thickness_mm` thick, under the lug. Bodies `Vessel <id> lug`,
  `… end plate`, `… pad`.
- `limpet_coil` (T4.3): `pipe_nps`/`schedule` from the pipe tables, `pitch_mm`, `turns` (or
  `end_axial_mm`), `hand`, `start_angle_deg`; a half pipe's centreline is on the shell's outside,
  a whole pipe touches it. **Beta:** modelled as the solid pipe swept along its centreline, with
  a warning; the bore and the half-pipe split are not cut (the kernel's booleans against a helix
  take tens of minutes) and appear on the drawing and in the BOM from the real section.
  Parameter `V<id>_<att>_length` is the developed length n·√((π·D)² + p²). Body `Vessel <id> coil`.
- `saddle`, Plan-2 D2.3: `sliding: true` (needs `anchor_bolts`) cuts slots `slot_mm` long (2 ×
  the hole) along the axis instead of round holes.
- Skirt, Plan-2 D2.1: `diameter_base_mm` flares the skirt: the inside runs straight from that
  diameter at the base to the top's; the wall is `thickness_mm` square to itself, the base ring
  must span it. More than 30° warns.

#### Plan-2 D2: skirt openings, internals and outfit
Each part is a body of its own, never joined to the shell, measured against its closed form;
`axial` and `angle_deg` place it as any attachment. Internals go in a straight cylinder and are
drawn dashed on the GA.
- `skirt_opening`: `purpose` `access`·`vent`·`pipe_sleeve`, `diameter_mm` (inside), `count` (1)
  evenly from `angle_deg`, `axial` at the centre; a sleeve `sleeve_thk_mm` (10 access, else 6)
  from where its outside meets the skirt's inside (less `inside_mm`, 0) to `projection_mm` (100;
  vents 50) past the skirt's outside; the skirt's plan cuts the hole (the BOM's handbook takes it
  off). Bodies `… sleeve[ <n>]`.
- `fireproofing`: concrete `thickness_mm` on the skirt's `outside` and `inside` (both default
  true), from `axial` (at least the base ring's top) up `height_mm`; weighed at 2400 kg/m³.
  Bodies `… outside`, `… inside`.
- `tray_ring`: `count` (1) rings `width_mm` × `thk_mm` inside the shell, `spacing_mm` apart
  upward, `axial` at the first ring's top; `downcomer {chord_mm, height_mm, width_mm, thk_mm}`
  adds two bolting bars under each ring where the downcomer's chord meets the shell. Bodies
  `… ring <n>`, `… ring <n> bar a|b`.
- `demister`: a pad `thickness_mm` (its underside at `axial`, `clearance_mm` 5 off the shell),
  grids `grid_thk_mm` (0) above and below, a `support_ring {width_mm, thk_mm}` (50 × 10) under
  it; the pad is weighed as wire mesh at 144 kg/m³. Bodies `… pad`, `… grid top|bottom`,
  `… support ring`.
- `baffle`: a plate `thk_mm` square to the axis, the shell's circle less `clearance_mm` (3)
  without the window `cut_mm` deep from the shell at `angle_deg`. `weir`: the segment
  `height_mm` deep from the shell at `angle_deg`, `thk_mm`. Bodies `… plate`.
- `impingement_plate`: `width_mm` across × `length_mm` along the axis × `thk_mm`, its back
  `gap_mm` in from the shell at `angle_deg`, on two bars `bar_thk_mm` (= `thk_mm`) to the shell.
- `distributor`: a header pipe `nps`/`schedule` across the shell through `angle_deg`,
  `length_mm` (ID − 100), `perforations {count, dia_mm}` along its underside, `capped` (true).
- `nameplate`: `plate {len_mm (along the axis), wid_mm, thk_mm}` `standoff_mm` (50) off the
  shell on two flat bars `bracket_thk_mm` (6) at its edges.
- `earthing_boss`: `count` (1) round bars `dia_mm` × `length_mm` square to the shell.
- `davit_socket`: a pipe `nps`/`schedule`, `length_mm`, parallel to the axis with its axis
  `standoff_mm` off the shell, its bottom at `axial` closed by a plate, two clips
  `clip_thk_mm` (12) to the shell.
- `platform` (vertical vessels): a deck `width_mm` wide, `gap_mm` (150) off the shell, over
  `sweep_deg` centred on `angle_deg`, its top at `axial`, `deck_thk_mm` (8); a 100 × 10 toe plate
  and, with `handrail` (true), Ø42 posts at most 1500 apart and top and mid rails on the outer
  edge. No support brackets yet.
- `ladder` (vertical vessels): two side rails `rail {width_mm, thk_mm}` (65 × 12) `width_mm`
  (450) apart, `standoff_mm` (200) off the shell, from `axial` up `height_mm`; rungs Ø
  `rung_dia_mm` (20) every `rung_spacing_mm` (300); a pair of brackets to the shell near the foot
  and every 2500 mm. No cage yet.

- Presets (T4.4): a support or detail with a `size_key` takes the fields of the matching
  preset row at every regenerate, the design's private table (`vessel.import_tables`) first,
  then the shipped `OD<mm>` presets (`docs/standards-library.md` §3.1); `standard_ref` names
  the sheet the key belongs to. Regenerate and inspect report `presets: [{id, row, private,
  verified, fields}]`.

- BOM (T4.5): `vessel.bom` lists every element, nozzle neck and flange, and support part with
  its measured weight (`inspect.measure` × density by material: stainless 8000, aluminium 2700,
  else 7850 kg/m³) beside a handbook value from the dimensions (`triya-vessel/src/bom.rs`), and
  totals empty, operating (`design_data.operating_weight_kg`, else empty + insulation +
  contents) and test (empty + the vessel full of water less the metal inside it), the
  placeholders named in the reply. Weights by case with centres of gravity, the material
  take-off and the datasheet: `triya/docs/weights-and-datasheets.md` (Plan-2 G).

- Editing (T5.1): `vessel.set {patch}` takes an RFC 6902 JSON Patch on the stored document
  (`[{op: "replace", path: "/elements/1/length_mm", value: 2600}]`), validated whole; the
  panels send one per edit. `vessel.element.add` / `vessel.attachment.add` / `vessel.support.add`
  lay given fields over defaults (the neighbour's thickness and the inherited diameter; a 4 in
  Sch 40 nozzle with a B16.5 Cl 150 WN RF flange, 200 from the OD; supports from the `OD<mm>`
  presets of the host, keeping that `size_key`; saddles in pairs at 20 % of the TL–TL from each
  TL). A nozzle added without `axial`, `angle_deg` or `frame` takes the first place on its host
  clear of the other nozzles (round the shell, then along it; along the top of a horizontal vessel). `vessel.datum` changes the datum and rewrites `axial.mm` of every datum-referenced
  attachment so it stays put (`keep_positions: false` keeps the numbers instead).
  `vessel.bom.export {format: csv|json, path?}` writes the BOM. The ribbon's buttons for commands
  that need a file or a choice are `<command>.start`: the app window asks for it. Without `index`/`before`/`after`,
  `vessel.element.add` puts a head or flat cover at the open end (the top, then the bottom) and
  anything else before a closing head; an element that becomes the bottom one gets its
  neighbour's diameter, as nothing below it is left to inherit from (the Vessel panel's move and
  delete do the same in their patch).

### 4.2 Kinds
| kind | fields |
|---|---|
| `nozzle` | `nps` (e.g. `"4"`), `schedule` (`"STD"`, `"XS"`, `"80"`…) or `neck_thk_mm`, `neck_type` = `pipe`·`lwn`·`forged`·`heavy_barrel`·`rolled`·`hub` (§4), `materials`, `hub`, `flange {standard: "B16.5"|"B16.47A"|"B16.47B"|"EN1092-1"|"custom", class, type: wn|so|lwn|blind|lj|sw|th|studding, facing: rf|ff|rtj, dims?}`, `projection {from: cl|od|insulation, mm}`, `inside_projection_mm` (0), `attach` = `set_in`·`set_on`, `pad {width_mm, thickness_mm}?`, `manway {davit: bool}?`, `outside_elbow?`, `oval?` (§4), `service` (text for the schedule). `host` is an element or another nozzle. Plan-2 D1.4/D1.5: `neck_type: heavy_barrel` with `neck_od_mm`, `bore_mm`; `flange.type: lwn` (integral ring) and `lj` (behind a stub-end lap); `fitting {type: coupling, class: 3000·6000, full?} · {type: outlet, weight}` instead of a pipe neck and flange; `extra_pads [{width_mm, thickness_mm}]` stacked on `pad`; RTJ facing cuts the groove from the ring-groove table; `gasket {kind: spiral_wound·flat·ring_joint}`, `bolting {stud_dia_mm?, nuts}`; `internal {length_mm, elbow? {turn: down·up·clockwise·counterclockwise, leg_mm}, perforations? {count, dia_mm}, capped}` (internal pipe, sparger); `vortex_breaker {style: cross·plate}`; `manway {cover (true), davit·hinge, kind: manway·handhole}`. Details build as `<id>#detail`. Since 0.4: `blind_cover: true` (needs a `flange`) bolts the class's blind flange on, with a gasket (a ring joint on an `rtj` face, else spiral wound) and studs unless `gasket`/`bolting` say otherwise; `flange.holes {at: straddle (default)·on_centreline·turned, deg}` places the bolt holes (`deg` from the straddling position, counter-clockwise looking at the face); `weld_prep {angle_deg (37.5), land_mm (1.6)}` bevels the end of a nozzle without a `flange` or `fitting` (absent: cut square), with ASME B16.25's compound bevel on walls over 22 mm; `pad` and `extra_pads` take `halves: true` (two halves, 3 mm apart, parted across the vessel's axis) and `tell_tale_mm` (that hole on the vessel's axis, one in each half). A coupling or outlet with no `projection` stands as far out as its table row is long |
| `saddle` | `width_mm`, `height_mm` (base to vessel bottom), `contact_angle_deg` (120), `web_thk_mm`, `rib_count`, `rib_thk_mm`, `base_plate {len_mm, wid_mm, thk_mm}`, `wear_plate {thk_mm, width_mm, angle_deg}?`, `anchor_bolts {count, dia_mm}?` — host must be a cylinder on a horizontal vessel |
| `leg` | `count` (pattern), `section` = `pipe {nps, schedule}` · `angle {size}` · `channel {size}` · `beam {height_mm, width_mm, web_mm, flange_mm, root_radius_mm?}`, `length_mm`, `attach` = `head`·`shell`, `base_plate?`, `start_angle_deg`, `pad?`, `bracing?` |
| `bracket` | `count`, `gusset {height_mm, width_mm, thk_mm}`, `top_plate {len_mm, wid_mm, thk_mm}`, `bottom_plate?`, `bolt_holes?`, `pad {thk_mm, margin_mm?}?` |
| `anchor_chair` | `count`, `height_mm`, `width_mm`, `gusset_thk_mm`, `top_plate_thk_mm`, `bolt_dia_mm`, `style` = `chairs`·`ring` — host must be a skirt |
| `stiffening_ring` | `section` = `bar {height_mm, thk_mm}` · `angle {size}` · `tee {web_height_mm, web_thk_mm, flange_width_mm, flange_thk_mm}`, `inside: bool` (false) |
| `limpet_coil` | `pipe_nps`, `schedule`, `pitch_mm`, `turns` or `end_axial_mm`, `start_angle_deg`, `hand` = `rh`·`lh`, `half_pipe: true` (D1.6: a hollow half pipe, flat side on the shell) |
| `jacket` (D1.6) | `gap_mm`, `thickness_mm`, `length_mm`: a conventional jacket shell `gap_mm` outside the host with a closure ring at each end |
| `lifting_lug` | `style` = `longitudinal`·`circumferential`·`trunnion`·`tailing`, `plate {len_mm, height_mm, thk_mm}`, `hole_dia_mm`, `pad?`, `trunnion_pipe {nps, schedule}?` |
| `skirt_opening` (D2) | `purpose` = `access`·`vent`·`pipe_sleeve`, `diameter_mm`, `sleeve_thk_mm?`, `projection_mm?`, `inside_mm` (0), `count` (1), `nozzle?` (the nozzle whose run leaves through it, §4) — host must be a skirt |
| `fireproofing` (D2) | `thickness_mm`, `height_mm`, `outside` (true), `inside` (true) — host must be a skirt |
| `tray_ring` (D2) | `width_mm`, `thk_mm`, `count` (1), `spacing_mm`, `downcomer {chord_mm, height_mm, width_mm, thk_mm}?` |
| `demister` (D2) | `thickness_mm`, `clearance_mm?`, `support_ring {width_mm, thk_mm}?`, `grid_thk_mm` (0) |
| `baffle` (D2) | `cut_mm`, `thk_mm`, `clearance_mm?` |
| `weir` (D2) | `height_mm`, `thk_mm` |
| `impingement_plate` (D2) | `width_mm`, `length_mm`, `thk_mm`, `gap_mm`, `bar_thk_mm?` |
| `distributor` (D2) | `nps`, `schedule`, `length_mm?`, `perforations {count, dia_mm}?`, `capped` (true) |
| `nameplate` (D2) | `plate {len_mm, wid_mm, thk_mm}`, `standoff_mm` (50), `bracket_thk_mm?` |
| `earthing_boss` (D2) | `dia_mm`, `length_mm`, `count` (1) |
| `davit_socket` (D2) | `nps`, `schedule`, `length_mm`, `standoff_mm`, `clip_thk_mm?` |
| `platform` (D2) | `width_mm`, `sweep_deg`, `gap_mm` (150), `deck_thk_mm?`, `handrail` (true) |
| `ladder` (D2) | `height_mm`, `width_mm` (450), `standoff_mm` (200), `rung_dia_mm?`, `rung_spacing_mm?`, `rail {width_mm, thk_mm}?` |
| `insulation_ring` | `width_mm`, `thk_mm`, `segments` |
| `clip` | `plate {len_mm, wid_mm, thk_mm}`, `count`, `purpose` (`ladder`·`platform`·`pipe_support`·`earthing`·`nameplate`) |

## 5. `design_data` (drawing/BOM only — Triya does no code calculations in the beta)
`code` ("ASME VIII-1 2025"), `mawp_int {kpa, at_c}`, `mawp_ext?`, `design_temp_c`, `mdmt_c`,
`hydrotest_kpa`, `pwht: bool`, `rt` ("Spot"/"Full"/"None"), `joint_eff`, `wind_code`,
`seismic_code`, `empty_weight_kg?`, `operating_weight_kg?`, `test_weight_kg?` (computed values
fill these when absent), `capacity_m3?`, `nameplate {serial, year}`.

Plan-2 G.1 (mass only, `vessel.weights`): `contents: [{name?, density_kg_m3, level_mm?, side?:
shell|tube}]` — what the vessel holds in operation, from the bottom up, each up to its level (a
vertical vessel's from the datum, a horizontal one's above the inside bottom of its largest
shell; absent: full; `side` for an exchanger); `lifting {exclude: [ids], include: [ids]}` — the
lifting weight leaves out fire-proofing, platforms and ladders, and `exclude`; `include` keeps
one.

## 6. Generated parameter names
Every emitted dimension becomes a user parameter `V<vessel-id>_<element-or-attachment-id>_<field>`
in mm/deg, e.g. `V101_E3_length`, `V101_N1_projection`. Users may edit them in upstream's
parameter table; `vessel.inspect` reports a drift warning when a parameter no longer matches the
document (the next regenerate rewrites it; `vessel.adopt_parameters` copies parameter values back
into the document — post-beta).

### 6.1 Storage and regeneration (T2.5, Plan-2 B.2 and B.4)
- A vessel lives in the design's **plugin data** (ADR-0005 amendment 1): `triya/model.json` (this
  document), `triya/regen.json` (what the last regeneration built) and `triya/meta.json`
  (upstream's plugin record). The metadata key `in.openengtools.triya.vessel` holds a marker,
  `{"schema", "store": "plugin_data", "model": "triya/model.json"}`. A `.sc` container keeps the
  files byte for byte, also in unmodified upstream.
- **Fallback** for plain-JSON saves (upstream refuses plugin data there): `vessel.storage {to:
  "metadata"}` keeps the document in the metadata as `{schema, store: "metadata", doc,
  generated}`. When its compact JSON is over 60 KiB, `doc` is replaced by `chunks: n` and the
  JSON text is split over `in.openengtools.triya.vessel.chunk-1…n` (each `{"text": …}`, at most 4
  chunks: upstream limits one value to 64 KiB and all metadata to 256 KiB). A beta design (no
  `store`) is read the same way and moves to plugin data the next time the vessel is stored.
- `vessel.regenerate` puts what it builds in the timeline folder `Vessel <id>` and records the
  feature ids, the folder id and one record per **part** (each element; each nozzle; each
  support or detail): a fingerprint of everything the part is built from, its features, and
  for a nozzle cut into its host, that host. The next regeneration keeps every part whose
  fingerprint is unchanged and whose features still exist, and rebuilds the rest, with two
  rules: a nozzle cut into its host that is rebuilt or removed takes the host with it, and a
  rebuilt host takes every nozzle on it. `{full: true}` rebuilds everything. A feature the user
  adds, even inside the folder, stays. The whole regeneration is one undo step; it reports
  `rebuilt`, `kept` and `removed`, publishes its progress (`commands::progress`) and stops at
  the next part when cancelled (`regen::cancel::request(thread)`), leaving the design as it was.
- `vessel.inspect` reports the resolved stations (profile, tangent line, half-apex, flange or base
  ring detail), the extent and TL–TL, warnings (cone angle, joint mismatch, derived bolt holes,
  parameters changed in the table), attachment flags, the parameters it would write and the plan.

## 6.2 Editing commands (Plan-2 B.5)
Every command below changes the stored document only (one undo step each); `vessel.regenerate`
then builds what changed. Positions are spots `{host, axial_mm | from_host_mm, angle_deg}`
(axial from the datum, as stations are measured) or rays `{origin, dir}` picked against the
analytic shell profiles (`triya-shapes`, no kernel).
| command | what it does |
|---|---|
| `vessel.place` | adds an attachment (`kind`, or a whole `attachment` object) at a spot or where a ray meets the shell; gives the next free id and `mark` |
| `vessel.move` | moves attachments to a spot or ray hit, or `by {axial_mm, angle_deg}`; refuses a position its host cannot carry |
| `vessel.copy` | `count` copies, each offset `by` from the last, with new ids and marks |
| `vessel.pattern` | `count` copies stepped by `angle_step_deg` and/or `axial_step_mm` |
| `vessel.mirror` | mirrors about the plane at `angle_deg` (azimuth) or `axial_mm` (girth); moves, or makes mirrored copies with `copy: true` |
| `vessel.renumber` | renumbers the marks of one family (nozzles `N`, manways `M`, supports `S`, details `D`) by elevation, angle or current order |
| `vessel.template.list` / `vessel.template.new` | the templates above |
| `vessel.sample.list` / `vessel.sample.open` | the samples above |
| `vessel.check` | clashes between attachment envelopes, gaps under `clearance_mm` (default 0: clashes only), nozzle footprints within `seam_clearance_mm` (default 50) of a girth seam, nozzle ends (flange, bolts, cover, weld end) that touch a wall or body flange or come nearer than `clearance_mm`, with the projection that clears them (`ends_near`), document errors; lists what has no envelope yet (Phase D2) |
| `vessel.storage` | moves the vessel between plugin data and the metadata fallback |

## 7. Analytic checks used by tests (inside dimensions)
- Cylinder metal volume: π/4·(OD² − ID²)·L (skeleton test: 1000 ID × 10 t × 2000 L → 63.46e6 mm³).
- Head volume (inside, excl. SF): hemi π·D³/12; 2:1 ellipsoidal π·D³/24; torispherical via the
  closed-form sum of the knuckle torus segment and the spherical cap (implemented in
  `triya-stdlib::head`; cross-checked against the C-coefficient table in tests with 1 %
  tolerance, exact formula with 0.1 %).
- Head blank/area: F&D curved area ≈ 0.9286·D² (handbook); Klöpper Aa ≈ 0.99·Da² + π·h1·Da.
- Coil length: π·D_coil·n / cos(atan(pitch/(π·D_coil))).

## 8. Example (abridged reference vessel A, see `beta-dod.md`)
```jsonc
{
  "schema": "triya.vessel/0.1", "id": "V-101", "title": "Reference vessel A",
  "global": { "orientation": "vertical", "datum": "bottom_tl", "diameter_basis": "inside" },
  "elements": [
    { "id": "E0", "kind": "skirt", "height_mm": 2500, "thickness_mm": 10, "diameter_mm": 1600,
      "base_ring": { "od_mm": 1900, "id_mm": 1500, "thickness_mm": 20 } },
    { "id": "E1", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1600, "thickness_mm": 12, "straight_flange_mm": 40 },
    { "id": "E2", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12 },
    { "id": "E3", "kind": "cylinder", "length_mm": 2500, "thickness_mm": 12 },
    { "id": "E4", "kind": "cone", "length_mm": 800, "diameter_small_mm": 1600, "diameter_large_mm": 2200, "thickness_mm": 14, "knuckle_large_mm": 100 },
    { "id": "E5", "kind": "cylinder", "diameter_mm": 2200, "length_mm": 2000, "thickness_mm": 14 },
    { "id": "E6", "kind": "head", "preset": "asme_fd", "thickness_mm": 14, "straight_flange_mm": 50 }
  ],
  "attachments": [
    { "id": "N1", "kind": "nozzle", "host": "E2", "axial": { "ref": "datum", "mm": 600 }, "angle_deg": 0,
      "frame": { "type": "radial" }, "nps": "6", "schedule": "STD",
      "flange": { "standard": "B16.5", "class": 150, "type": "wn", "facing": "rf" },
      "projection": { "from": "cl", "mm": 1100 }, "attach": "set_in", "pad": { "width_mm": 50, "thickness_mm": 12 }, "service": "Inlet" },
    { "id": "N2", "kind": "nozzle", "host": "E3", "axial": { "ref": "datum", "mm": 4500 }, "angle_deg": 90,
      "frame": { "type": "hillside", "offset_mm": 300 }, "nps": "3", "schedule": "XS",
      "flange": { "standard": "B16.5", "class": 300, "type": "wn", "facing": "rf" }, "projection": { "from": "od", "mm": 200 } },
    { "id": "M1", "kind": "nozzle", "host": "E6", "axial": { "ref": "host_from", "mm": 0 }, "angle_deg": 180,
      "frame": { "type": "parallel_to_axis", "radius_mm": 600 }, "nps": "24", "schedule": "STD",
      "flange": { "standard": "B16.5", "class": 150, "type": "wn", "facing": "rf" }, "projection": { "from": "cl", "mm": 1600 },
      "manway": { "davit": true }, "service": "Manway" },
    { "id": "L1", "kind": "lifting_lug", "host": "E5", "axial": { "ref": "host_from", "mm": 1000 }, "angle_deg": 90,
      "frame": { "type": "radial" }, "style": "longitudinal", "plate": { "len_mm": 300, "height_mm": 200, "thk_mm": 25 }, "hole_dia_mm": 60,
      "standard_ref": { "org": "EIL", "number": "7-12-0024", "rev": "5" }, "size_key": "LL-25" },
    { "id": "R1", "kind": "stiffening_ring", "host": "E3", "axial": { "ref": "host_from", "mm": 1250 }, "angle_deg": 0,
      "frame": { "type": "radial" }, "section": { "bar": { "height_mm": 100, "thk_mm": 12 } } },
    { "id": "C1", "kind": "limpet_coil", "host": "E2", "axial": { "ref": "host_from", "mm": 200 }, "angle_deg": 0,
      "frame": { "type": "radial" }, "pipe_nps": "2", "schedule": "40", "pitch_mm": 150, "turns": 12, "hand": "rh", "half_pipe": true }
  ]
}
```
