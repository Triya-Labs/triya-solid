# Shell-and-tube exchangers (`triya-hx`, Plan-2 E1)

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
| TB | tube bundle envelope at the outer tube limit (two segments for F, G, H; a half-sphere ring at U bends) |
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
| `hx.pull {distance_mm?, steps?}` | checks the bundle pull in a scratch copy: drives the slider (or moves the bodies) step by step and runs `inspect.clearance` against the shell; the design does not change |

Block fields: `shell_id_mm`, `tube_length_mm`, `kettle_id_mm`, `tubes {od_mm, pitch_mm,
layout_deg, passes}`, `shell_thk_mm`, `tubesheet_thk_mm`, `floating_tubesheet_thk_mm`,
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
baffle, the floating tubesheet, a T head whole, a P skirt, a C channel) and checks it against the
shell's bodies. The front head and, for S and P, the floating head cover come off first, as in
the shop.

## 5. Derived defaults (`rules.rs`)

Shell wall ≈ 1 % of the diameter + 4 mm (≥ 8). Girth flanges: tapered hub 1.6 t, studs 20 … 36 mm
by diameter in multiples of four, about four diameters apart. Tubesheet 6 % of the diameter +
20 mm; covers 5 % + 20 mm; partitions 10, 12 or 16 mm. Outer tube limit: diameter less 12 (15 above
1000 mm) for fixed and U bundles; for floating heads from the head's own geometry. Channel length
max(0.5 D, 300, nozzle + 250). Kettle 1.6 × the port. Expansion joint 12 % of the diameter
(75 … 200), bellows 6 % (40 … 100). Nozzles: the NPS nearest 0.25 D (shell side) and 0.2 D (tube
side), B16.5 class 150 weld neck. Pitch 1.25 × tube OD, 30° layout.
