# Shell-and-tube exchangers (`triya-hx`, Plan-2 E1, E2)

Modelling only. Triya draws an exchanger's geometry; it never sizes one. Every dimension the
user leaves out comes from round-number proportions in `triya/crates/triya-hx/src/rules.rs`,
labelled **"derived defaults, not a code check"** wherever they are shown (owner decision
2026-12-01: no calculations ever). No TEMA, ASME or EIL table is copied; the letters below are
described in our own words.

## 1. The designation

Three letters and an optional size: `AES 600-6000` (shell inside diameter 600 mm, tubes 6000 mm),
`AKT 600/1000-6000` for a kettle (port 600, kettle shell 1000).

| letter | front head (stationary end) |
|---|---|
| A | channel with a bolted flat cover; the channel is bolted to the tubesheet |
| B | bonnet: a 2:1 dished head on a short channel, bolted to the tubesheet |
| C | channel welded to the tubesheet, bolted flat cover (the channel comes out with the bundle) |
| N | channel welded to the tubesheet and the tubesheet to the shell, bolted flat cover |
| D | high-pressure closure, simplified to a thick barrel and a thick unbolted closure plate |

| letter | shell |
|---|---|
| E | one-pass shell |
| F | two-pass shell: a longitudinal baffle |
| G | split flow: a longitudinal baffle, shell nozzles at the middle |
| H | double split flow: a longitudinal baffle, two pairs of shell nozzles |
| J | divided flow: one inlet in the middle, two outlets |
| K | kettle: a small port shell, an eccentric cone up to a larger shell, a weir |
| X | cross flow: inlet and outlet in the middle, top and bottom |

| letter | rear head |
|---|---|
| L | fixed tubesheet bolted to a channel with a bolted flat cover |
| M | fixed tubesheet bolted to a bonnet |
| N | fixed tubesheet welded to the shell, channel with a bolted flat cover |
| P | outside-packed floating head: the floating tubesheet's skirt runs through a packing gland |
| S | floating head with a split backing ring inside a bolted shell cover |
| T | pull-through floating head (the head bolts straight to the floating tubesheet) |
| U | U-tube bundle in a shell closed by a dished head |
| W | externally sealed floating tubesheet: packing and a lantern ring between two flanges |

Refused, with the reason in the reply (`Designation::check`): a kettle with anything but T or U;
a C front with a fixed rear; an N or D front with a floating rear (P, S, T, W); tube passes other
than 1, 2, 4, 6, 8; a U bundle with other than 2 or 4 passes; one pass through a P, S or T head.

## 2. How it is built

An exchanger **is a vessel document** (`triya.vessel/1.0`, horizontal, datum at the left tangent
line) with an `exchanger` block. Nothing in the vessel engine is exchanger-specific:

- **Pressure parts are vessel elements**, composed from the block by `compose::elements`:
  channels and shells are cylinders, covers and tubesheets are `flat_cover`s (bolted between two
  body flanges, or welded), girth flanges are `body_flange`s with gaskets and studs, an expansion
  joint is a run of cones and a cylinder, a kettle's step is an eccentric cone.
- **Everything else is a part** from the vessel engine's parts hook (`triya_vessel::ext`,
  registered by `triya_hx::register`): the bundle envelope, inner double tubesheets, pass
  partitions, longitudinal baffle, floating head, weir and stacked-unit supports. Each is a
  separate body with a closed-form volume, so `vessel.regenerate` measures it and `vessel.bom`
  and `vessel.inspect` list it.
- **After the build** a post hook moves the bodies into components and copies stacked units.
- **Nozzles and saddles** are ordinary vessel attachments added by `hx.new` (switch off with
  `defaults: false`); move or delete them like any other.

### Role ids

`compose` gives every element a fixed id, and the parts find their stations by it. Change an
exchanger with `hx.set`, which composes the stack again; editing these elements by hand works
until the next `hx.set`.

| id | element | id | element |
|---|---|---|---|
| FC | front cover (closure plate for D) | SF2 | shell rear flange |
| FCF | front cover flange | SCF | shell cover flange (S, T) |
| FCH | channel (barrel for D) | SC | shell cover cylinder |
| FBH | bonnet head (B) | SCH | shell cover head |
| FTF | channel flange at the tubesheet | TS2 | rear fixed tubesheet (L, M, N) |
| TS1 | stationary tubesheet | RTF | rear channel flange at the tubesheet |
| SF1 | shell front flange (pulled bundles) | RCH | rear channel |
| SH | shell (SH1, SH2 either side of a joint) | RCF | rear cover flange |
| EJ1… | expansion joint pieces | RC | rear cover |
| KC, KS, KH | kettle cone, shell, head | RBH | rear bonnet head (M) |
| SHH | U shell's closing head | | |

| part id | what |
|---|---|
| TB, TB2… | tubes: at envelope level the bundle envelope at the outer tube limit (two segments for F, G, H; a half-sphere ring at U bends); at outline and full level the tubes, dummy tubes and U-bends (§6) |
| BF, BF2… | baffles and support plates (`BF1`… `S1`…, a piece each) |
| TR | tie rods, and their spacers below envelope level |
| SL | sealing strips |
| IP | impingement plates |
| FHP | pass partitions in a floating head (S, T, P) |
| TSD | inner tubesheets of a double tubesheet |
| PP1, PP2 | pass partitions in the front and rear channels |
| LB | longitudinal baffle (F, G, H) |
| FH | floating head parts (floating tubesheet, backing ring halves, gasket, flange, dish, studs; P skirt, packing, gland; W packing and lantern ring) |
| WR | kettle weir |
| SS | stacked units' intermediate supports |

## 3. Commands

| command | what |
|---|---|
| `hx.new {designation, size?, fields?, id?, title?, replace?, defaults?}` | a new exchanger; replies with every dimension, the ones taken from the rules (`derived`), the layout along the axis and the bundle pull length |
| `hx.set {designation?, fields?, defaults?}` | change the letters or any field (`null` goes back to the rule); attachments whose element is gone are dropped and listed |
| `hx.inspect` | what the block resolves to, without building |
| `hx.types` | the letters this modeller builds, in words |
| `hx.layout {holes?}` | the tube layout: every hole (`R<row>-<col>`, u, v, kind, pass), the lanes, the counts (tubes, per pass, plugged, removed, tie rods, dummies), the baffles and the bundle's BOM and weight |
| `hx.tube.set {od_mm?, wall_mm?, pitch_mm?, layout_deg?, passes?, material?}` | the tubes (`null` back to the rule) |
| `hx.bundle.set {pass_lane_mm?, u_lane_mm?, tie_rods?, impingement?, sealing_strips?, drill_plates?, edits?, clear_edits?}` | the layout's lanes, tie rods, impingement and the hole edits (`[{hole \| at, as}]`, `as` = tube, plug, removed, tie_rod, dummy) |
| `hx.baffles.set {kind?, cut_pct?, orientation?, spacing_mm?, inlet_mm?, outlet_mm?, thickness_mm?, clearance_mm?}` | the baffles or support plates |
| `hx.lod {level, regenerate?, join_nozzles?}` | envelope, outline or full; regenerates unless `regenerate: false` |
| `hx.pull {distance_mm?, steps?}` | checks the bundle pull in a scratch copy: drives the slider (or moves the bodies) step by step and runs `inspect.clearance` against the shell; the design does not change |

Block fields: `shell_id_mm`, `tube_length_mm`, `kettle_id_mm`, `tubes {od_mm, pitch_mm,
layout_deg, passes, wall_mm, material}`, `bundle {…}`, `baffles {…}`, `lod`, `shell_thk_mm`, `tubesheet_thk_mm`, `floating_tubesheet_thk_mm`,
`cover_thk_mm`, `otl_mm`, `pass_partition_thk_mm`, `channel_length_mm`, `double_tubesheet
{gap_mm}`, `expansion_joint {kind: flanged_flued | bellows, height_mm, convolutions,
thickness_mm}`, `weir_height_mm`, `stacked {units, spacing_mm}`, `components` (default true).

## 4. Components and the bundle pull (E1.5)

After every regeneration the bodies go into `<tag> front`, `<tag> shell`, `<tag> rear` and
`<tag> bundle` (made once, kept). When the bundle comes out (rear P, S, T, U or W with an A, B or
C front) the bundle is joined to the shell by the slider `<tag> bundle pull`, from 0 to minus
the bundle's length along the axis. The body transfers are timeline features the next
regeneration deletes and makes again; the components and the joint stay.

`hx.pull` moves what comes out with the bundle (the bundle, inner tubesheets, longitudinal
baffle, the floating tubesheet, a T head whole, a P skirt, a C channel, and since E2 the baffles, plates, tie rods
and tubes) and checks it against the shell's bodies. The front head and, for S and P, the
floating head cover come off first, as in the shop, with S's backing ring and P's skirt flange
(a split ring, wider than the shell's bore). E2 also removed the slider's `flip`, which turned
the bundle end for end when the app solved the joint (and, in a headless check, took it out of
the shell altogether, so E1's AEP pull passed through its skirt flange unseen).

## 5. Derived defaults (`rules.rs`)

Shell wall ≈ 1 % of the diameter + 4 mm (≥ 8). Girth flanges: tapered hub 1.6 t, studs 20 … 36 mm
by diameter in multiples of four, about four diameters apart. Tubesheet 6 % of the diameter +
20 mm; covers 5 % + 20 mm; partitions 10, 12 or 16 mm. Outer tube limit: diameter less 12 (15 above
1000 mm) for fixed and U bundles; for floating heads from the head's own geometry. Channel length
max(0.5 D, 300, nozzle + 250). Kettle 1.6 × the port. Expansion joint 12 % of the diameter
(75 … 200), bellows 6 % (40 … 100). Nozzles: the NPS nearest 0.25 D (shell side) and 0.2 D (tube
side), B16.5 class 150 weld neck. Pitch 1.25 × tube OD, 30° layout.

## 6. Tube bundles (Plan-2 E2)

**The layout** (`triya_shapes::tubesheet`, pure geometry) is drawn on the tubesheet as seen from
the front (channel) end: u to the right (world −Y), v up (world +Z), azimuth clockwise from the
top. A hole is in the layout when its tube fits the outer tube limit. Lattices: 30° (rows
p·√3/2 apart, holes p apart, staggered), 60° (rows p/2, holes p·√3), 90° (square), 45° (rotated
square). Pass lanes are horizontal bands between rows: placed at equal areas, then moved half a
row at a time while that evens out the tubes per pass (to within a row); each band picks the
centring that fits more tubes. A U-bundle is two mirrored
halves about its bend lane (holes in pairs, one U-tube each); 4 passes in a U-bundle are
quadrants (a vertical lane too). F, G and H shells add the longitudinal baffle's lane. Tie rods
take the outer holes nearest evenly spread azimuths; an impingement zone (under each shell inlet
nozzle when there is an impingement plate) removes the holes under the plate.

**Hole edits** are the user's: plug (hole in the tubesheets, no tube), removed (no hole), tie rod,
dummy (a solid bar through the baffles, no tubesheet hole), tube. An edit is kept by its position,
so it survives changes that keep the hole; one that no longer matches a hole is reported in
`warnings`. In a U-bundle an edit applies to both legs.

**Baffles** (`baffles.kind`): single segmental (default; cut 25 %, horizontal cut, vertical for
F, G, H), double segmental (a centre piece and two wings, alternating), support plates only
(K, X, and U bundles add one before the bends), none. Spacing is the least face-to-face distance;
the count comes from the bundle's length between the inlet and outlet spacings. Sealing strips
(one pair by default when the gap outside the bundle exceeds 30 mm), impingement plates (none by
default for a kettle).

**Levels of detail** (`lod`):

| level | tubes | holes |
|---|---|---|
| envelope (default) | E1's envelope at the outer tube limit | none |
| outline | every tube as a solid rod (a row of tubes is one body) | the outer row's and the tie rods' |
| full | every tube hollow, U-bends revolved, dummy tubes and spacers | every hole in the tubesheets; in the baffles and support plates too up to 3,000 holes (`bundle.drill_plates` overrides) |

**How a bundle is built.** The kernel's work grows with what it cuts, so each distinct thing is
modelled once and the rest are copies:

- One tube is modelled, copied to the start of each row, patterned along the row and joined into
  one body of separate pieces. (Moving bodies into a component is a feature a body, each holding
  the model's body list, so 2,000 separate tubes ran out of memory there.)
- A single segmental bundle has two distinct baffles however many it has: each is drawn once with its
  holes, the others are copies moved along the axis. Tie rods and spacers are copied the same way.
  A copy's volume is its source's, so only distinct parts are measured. A row or plate whose copy
  fails is built on its own.
- Holes are drawn, not cut: a baffle's sketch holds its outline and the holes inside it, and only
  the holes across its cut edge are cut, together. A tubesheet's core is taken out and put back as
  a disc drawn with its holes. A cut's time grows with the square of the holes (2,000 in a plate:
  47 s with a tool each, 26 s with one joined tool, 8 s drawn). The circles go into the sketch in
  one step, as a drawing (`sketch.insert_dxf` with `text`); a circle a step takes 40 s there.
- Holes belong to the tubesheet or plate they are in: the element hook (`ext::register_element`)
  makes the stack's tubesheets' holes, and a floating or inner tubesheet is a part with its holes. So a
  change elsewhere makes none of them again. Holes that fail leave the plate whole, with a warning.

Changing the level is one field (`hx.lod … regenerate: false`), so it is instant; the 3D rebuild
runs off the window thread in the app.

**The bundle BOM** (`vessel.bom`, through the BOM hook in `triya_vessel::ext`) weighs the tubes
(straight length, or legs and bend for each U-tube), dummy tubes, tie rods, spacers, baffles and
support plates net of their holes, sealing strips and impingement plates from the layout, the
same at every level of detail; the bundle's bodies are not weighed.

**Derived defaults** (shown under `derived`, never a code check): tube wall 1.65 mm to 16 mm OD,
2.11 to 25.4, 2.77 above; pass lane = OD + partition + 8 (rounded up); U lane ≥ 3 OD; tie rods 4 …
12 by shell diameter, 10, 12 or 16 mm; baffle clearance 3 … 8 mm and thickness 6 … 12 mm by
diameter; baffle spacing 0.4 D (≥ 150, in steps of 25); tubesheet holes OD + 0.2, baffle holes
OD + 0.8.

**The tubesheet editor** (Vessel panel, Bundle page, exchangers only; `triya_ui::bundle`): the
layout drawn to scale with the shell, baffle edge, OTL and lanes; holes coloured by pass, tie rods
and edits marked; click or drag a box with a tool (plug, remove, tie rod, dummy, tube) to edit;
counts per pass and the bundle weight above it; the level of detail switch regenerates.
