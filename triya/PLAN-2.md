<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Triya 2.0: SolidCraft 0.53 base, pressure-vessel and exchanger modeler

Plan rev A, 1 Dec 2026. **Approved by the owner on 2026-12-01 13:49Z** ("Approve, run threads
automatically"). This file is the committed copy of the approved plan (published as an artifact,
also in the project files as `plans/triya-2-plan.html`). It supersedes `triya/PLAN.md` for all
work after the beta; `triya/PLAN.md` stays as the record of Phases 0 to 7. Live status is in
`triya/PROGRESS.md`; per-phase handoff notes are in `triya/docs/handoff/<phase>.md`.

Move Triya from SolidCraft v0.25.1 to v0.53.0 with Clay as the light default, then grow the vessel
module into a full pressure-vessel modeler and a TEMA shell-and-tube exchanger modeler. You build
by placing parts on the model, not by filling tables. Drawings are generated as upstream drawings
you can keep editing. Modelling only: no design calculations.

| | |
|---|---|
| Base before the plan | SolidCraft v0.25.1 (main a388c84) |
| Target base | SolidCraft v0.53.0 (3e72c48, 30 Nov 2026) |
| Owner answers | v0.53.0 tag · Clay · GA as upstream drawing · no calculations · TEMA S&T · no deadline |

## Phase map

Each phase is one thread. A thread starts when every phase it names has merged. Phases in the
same wave run in parallel and own different crates, so their PRs don't collide. Owner review
gates: after C (workspace UX), after F1 (GA drawing look), at H (release tag).

| Wave | Phase | Lane | Title | After / scope |
|---|---|---|---|---|
| 1 | A | Platform | Upgrade to 0.53 | Merge v0.53.0 · Clay · kernel re-baseline |
| 2 | B | Model & core | Model 1.0 | after A · schema, storage, fast regenerate |
| 3 | C | Workspace UX | Vessel workspace (owner gate) | after B · tree, inspector, place tools |
| 3 | D1 | Pressure vessel | Shells & nozzles | after B · seams, heads, nozzle detail |
| 3 | F1 | Drawings | Vessel GA drawing (owner gate) | after B · composer on upstream drawings |
| 4 | D2 | Pressure vessel | Supports & internals | after D1 |
| 4 | E1 | Exchanger | TEMA exchanger | after D1 · heads, shells, tubesheets |
| 5 | E2 | Exchanger | Tube bundle | after E1, C · layout, baffles, editor |
| 6 | F2 | Drawings | Exchanger & detail sheets | after E2, F1 |
| 6 | G | Model & core | Weights & datasheets | after D2, E2 · CoG, MTO, import |
| 7 | H | Release | Ship Triya 2.0 (owner gate) | after all · web, R2, samples, tag |

## 1. Decisions in this plan

Your six answers are fixed. The rest are my calls, with the reason. Each one goes into PROGRESS.md "Decisions" and, where it changes architecture, into an ADR. If you disagree with any line, say which one and I'll revise before Phase A starts.

| # | Decision | Why |
| --- | --- | --- |
| O1 | Upstream base is the **v0.53.0 tag**, merged with a merge commit. | Your answer. A release tag is a tested state; main moves about a thousand commits a day. |
| O2 | **Clay** is the theme on a new install, in fixed light mode (it doesn't switch with the OS). Saved preferences are kept. | Your answer. Clay and Clay Dark are still built into 0.53; upstream's default is still "dark". |
| O3 | The **GA is an upstream drawing**, composed by Triya's rules and editable afterwards. | Your answer. Upstream now has sheets, exact hidden lines, sections, tables, parts lists and PDF/DXF export. |
| O4 | **Modelling only**: no design calculations. | Your answer. Geometric checks (clashes, clearances) are not calculations and stay in. |
| O5 | Exchangers: **TEMA shell-and-tube**, every front, shell and rear type. | Your answer. Hairpin, double-pipe and air coolers are later. |
| O6 | **No deadline**: phases are sized by effort. | Your answer. |
| T1 | Stay a **native overlay**, not an upstream plugin. | Upstream plugins are desktop-only, run sandboxed WebAssembly and ship no UI code. Triya's PWA and its interactive tools need native Rust. |
| T2 | Save the model in **plugin data** (`triya/model.json`), with a metadata marker. | No 256 KiB cap or chunking, and upstream saves it back untouched. Exchangers need the room. |
| T3 | **One model**, `triya.vessel/1.0`, with an optional exchanger block. 0.1 files upgrade when they open. | An exchanger is a vessel plus a bundle; one model means one engine for shells, nozzles and supports. |
| T4 | Rename Triya's `drawing.generate_ga` and `drawing.export` to `vessel.ga.*`, with the old ids kept as aliases for one release. | Upstream 0.53 has its own `drawing.export`, so our extension slot would refuse ours as a duplicate. The `drawing.*` namespace is upstream's. |
| T5 | A dedicated **Vessel workspace** with its own tabs and layout. If Phase A finds it needs more than about 10 seam lines, we keep the VESSEL tab and docked panels instead. | A PV Elite-like flow wants its own screen. 0.53 already switches between workspaces (Design, Render, Drawing and plugin ones). |
| T6 | **Fast feedback first**: the 2D strip, the orientation wheel and the 3D ghosts are analytic and instant; the solid regenerates incrementally in the background. | Booleans on curved shells are the slow part, so the user should never wait on them to see a change. |
| T7 | Bundles have **three levels of detail**; drawings and counts always come from the exact layout. | Thousands of tube holes as solid booleans would make every edit slow, in the browser above all. |
| T8 | **Re-baseline every kernel workaround** on solidcore, and drop each one that is no longer needed: conic arcs, separate-body nozzles, no fillets on curved edges. | truck is gone. The workarounds were for its weak spots, and solidcore may not share them. |
| T9 | Our SVG, DXF and PDF writers are **retired after a parity check**; the analytic view generator stays for diagrams. | One drawing path to maintain. Upstream's PDF embeds fonts, which ours never did. |
| T10 | Serve the web **wasm from R2** (brotli), as you approved on 28 Oct. | gzip was already 26.8 MiB at 0.25, over Cloudflare's 25 MiB per-file limit, and 0.53 is bigger. |
| T11 | Display units **mm or inch** through upstream's display units; the model stays in mm. | Engineers on imperial projects need inch display, and storing mm keeps one truth. |
| T12 | Standards data keeps the **two-source rule**. TEMA and ASME tables are not copied: rule tables hold derived defaults, and licensed or company tables come in through private import. | The same policy as ADR-0007, extended to TEMA, B16.20 gaskets, B16.11 fittings and B16.47. |

## 2. What SolidCraft 0.53 changes for Triya

Checked against the v0.53.0 tag in this session. Upstream has also merged 1,244 commits since the tag, so the next upgrade will be big again. We stay on the tag until you ask for another one.

| Area | In v0.53.0 | What it means for Triya |
| --- | --- | --- |
| Kernel | truck is removed. The B-rep kernel is **solidcore**, a Rust port of NVIDIA's SMLib (Apache-2.0), vendored in `solidcore/`. An optional OCCT backend is for measurement only and off in every build. | Every Triya geometry test is re-run, with volumes and timings recorded. We never turn on the OCCT feature (LGPL). |
| Drawings | A full Drawing workspace: sheets, base, projected, section, detail, auxiliary and break views; dimensions, chains, balloons, notes, centre marks, hole callouts, weld symbols, tables, parts lists, revision tables, title-block templates, sheet sketches and fills; export to PDF, DXF, SVG and PNG. | The GA moves onto it (O3). `drawing.export` clashes with our id (T4). |
| Workspaces | Design, Render, Drawing and `plugin:<id>`, with per-workspace tabs and saved panel layouts. | The Vessel workspace (T5). |
| Plugins | WebAssembly components with schemas, menu and ribbon slots, declarative panels, and design storage of up to 16 MiB. Desktop only. | Not our runtime (T1), but `Document.plugin_data` is the storage we need (T2). |
| Frames and weldments | Structural members from named steel sizes or your own profile, end caps, gussets, copes and weld graphics. | Legs, bracing, ring girders and ladders can use upstream frame members instead of our own sweeps. |
| Assemblies | Components, links, joints, motion, configurations and a BOM. | Exchanger parts become components. The bundle can slide out on a joint to check pull space. Configurations can hold design variants. |
| Commands | `command_specs()` is now cached once; every command needs input and output schemas. | Triya registers before the first lookup, as it already does. Every `vessel.*` and `hx.*` command gets schemas. |
| CLI | `apps/solidcraft-cli/src/main.rs` is one line calling `solidcraft_cli::run()`. | triya-cli drops its `build.rs` source-copy trick and calls the library. |
| Web | A compute worker runs the app's own wasm off the page thread. | Vessel regenerate in the browser can run there. |
| Themes | Clay and Clay Dark are built in. There are day and night theme slots; the default is still dark. | Clay as the default for new installs, through `triya_ui::load_prefs_or_defaults`, with no seam. |
| Size | 18,600 files changed, mostly solidcore, its test corpus and docs. | Disk and build time go up. CI caching and the Triya CI job split are revisited in Phase A. |

## 3. Keep, port or replace

Triya today is about 20,500 lines of Rust across 5 crates and 3 apps. Most of the value is in the vessel model, the rules and the standards tables, and all of that carries over. What changes is how geometry gets drawn on paper, how the user edits, and where the model is saved.

| Triya piece | Verdict | What happens |
| --- | --- | --- |
| triya-vessel: model, evaluator, stations, datums | Keep | Becomes `triya.vessel/1.0` with a migration from 0.1; adds marks, units and the exchanger block. |
| triya-vessel: emitter (sketch, revolve, cut, pattern) | Port | Same command plan on solidcore. Workarounds are re-tested and removed where they no longer help (T8). Gains incremental regenerate. |
| triya-vessel: volume checks against closed forms | Keep | Kernel-agnostic safety net and the backbone of the tests. |
| Nozzle boolean fallback (separate body + flag) | Keep | Kept as the safety net, but expected to fire far less. Phase A counts how often it fires on vessels A, B and C. |
| triya-stdlib tables (B16.5, B16.47A/B, B36.10, B36.19M, presets) | Keep | Extended with tube gauges, gaskets, fittings, TEMA rule defaults and frame sizes, under the two-source rule. |
| triya-drawing: rule engine (views, dimension lanes, tables, layout) | Port | Becomes `triya-ga`, which writes upstream drawing commands instead of paper. |
| triya-drawing: SVG, DXF and PDF plotters and preview | Replace | By upstream's export and Drawing workspace, after the parity check (T9). |
| triya-ui: Vessel panel (Stack, Attachments, Plan, JSON, Drawing) | Replace | By the Vessel workspace. The edit helpers (JSON patches, off-thread regenerate) are reused; the JSON page stays as an expert view. |
| triya-brand, About, icons, PWA manifest | Keep | The app-bar name and mark seams are rewritten for the new app bar. |
| apps/triya (desktop), triya-web, triya-cli | Port | The web shell is re-merged from upstream's (playbook §5); the CLI calls `solidcraft_cli::run`; the desktop shell follows the new `SolveApp` API. |
| Metadata storage with chunking | Replace | By plugin data (T2), with chunks kept as the fallback for plain-JSON saves. |
| Cloudflare Worker serving gzip wasm | Port | wasm moves to R2 with brotli (T10). |

## 4. Trial merge on this machine

#### Text conflicts (10)

`Cargo.toml`, `Cargo.lock`, `crates/engine/src/cmd/mod.rs`, `xtask/src/layers.rs` (our seams, re-placed in minutes); `crates/ui-egui/src/toolbar.rs`, `home.rs`, `help.rs` (the "Triya CAD 3D" name and mark seams 16 to 19, which need rewriting because the app bar moved into `ui-kit/app_bar_layout`); `README.md`, `NOTICE`, `.gitattributes` (ours win).

The VESSEL tab seam in `workspace.rs` and the six catalog lines merged cleanly.

#### Compile of Triya crates (cargo check, Rust 1.99.1)

| Crate | Result |
| --- | --- |
| triya-stdlib, triya-brand | Compile unchanged |
| triya-vessel | Compiles unchanged (5 warnings). The command-plan design paid off. |
| triya-drawing | 2 errors: `Vec2` moved to solidcore's record type, and `write_dxf_drawing` became `write_dxf_drawing_units`. That module is retired in F1 anyway. |
| triya-ui | 9 name errors: `Tokens` moved to the theme crate (6), `i18n::tr` moved (1), and the app-name and mark seams (2). More type errors may surface once these are fixed. This UI is replaced in C. |
| triya-cli | Build script fails: upstream's `main.rs` is now one line. Rewritten to call `solidcraft_cli::run`. |
| triya (desktop), triya-web | Not reached (they depend on triya-ui). |

So Phase A is mostly re-placing seams, re-merging the web shell and re-measuring, not rewriting Triya.

## 5. How modelling will feel

The goal is the flow of PV Elite or AutoPIPE Vessel: you stack elements one after another and drop components onto the vessel, and the model, the elevation and the orientation update right away. Everything you do in the UI is also a command, so MCP, the CLI and scripts can do the same things.

### The Vessel workspace

Wireframe, not a design. The workspace sits next to upstream's Design, Render and Drawing workspaces and has its own ribbon tabs and panel layout.

```
Triya CAD 3D | BUILD  NOZZLES  SUPPORTS  INTERNALS  EXCHANGER  CHECK  DRAWING  REPORT
Quick add: + Cylinder · + Cone · + 2:1 Head · + F&D Head · + Flange pair · + Skirt
Place: Nozzle · Manway · Saddle · Lug · Clip                 mm ▾ · Regenerated 0.8 s ✓

Component tree                 3D view (ghost nozzle,        Inspector: N3
V-101 Vertical drum            elevation/azimuth/            Size        NPS 3 Sch 80
├ E1 Skirt 1600 × 2200         projection handles)           Flange      B16.5 Cl150 WN RF [2-source]
├ E2 2:1 head                                                Elevation   5 450 mm
├ E3 Cylinder 1600 × 3000                                    Azimuth     45°
│ ├ N1 6″ 300# WN, 90°                                       Projection  250 from OD
│ ├ N2 4″ 150# WN, 180°                                      Frame       Radial
│ └ M1 20″ manway, 0°                                        Pad         none
├ E4 Cylinder 1600 × 2400                                    Service     Inlet
│ └ N3 3″ 150# (placing…)                                    Checks
├ E5 2:1 head                                                ⚠ N3 pad would overlap the
│ └ N4 2″ vent                                                 E3/E4 seam (38 mm)
└ Supports: skirt E1
Elevation strip (bottom ← → top): drag seams and nozzles, + inserts an element
```

**Quick add bar.** Adds the next element above (or after) the selected one. It inherits diameter, thickness, material and corrosion allowance, so a whole shell takes one click per element.

**Place tool.** A ghost nozzle follows the cursor over the shell or head, snapping to 5° and 10 mm, or to 22.5° and 50 mm with Shift. A click drops it, and the inspector opens on it.

**Handles.** Drag the elevation arrow, the azimuth ring, the projection arrow and the tilt ring right on the 3D part. Ctrl-drag copies it, and "Pattern" spreads n copies around the shell.

**Elevation strip.** A true-scale 2D elevation along the bottom. Drag a seam to change a length, drag a nozzle up or down, and click a "+" between elements to insert one.

**Orientation wheel.** The plan view with 0° and plant north. Drag nozzles around it, and pad overlaps light up.

**Inspector.** Shows only the fields that matter for the selected part. Values from the standards tables carry a source badge (two-source, unverified or private), and inherited values show grey until you change them.

**Live checks.** Geometry rules only, not calculations: clashes, nozzles too close to seams or knuckles, pad overlaps, supports hitting nozzles, missing table rows and unverified data in use.

**Nozzle schedule grid.** An optional spreadsheet view for bulk edits. Paste a schedule from Excel, map the columns, and every row becomes a placed nozzle.

### Building vessel A in the new workspace

1. New ▸ Template "Vertical drum on skirt". Type the tag, ID 1600 and TL–TL 8000. You get a skirt, two 2:1 heads and one course, already regenerated.
2. Select the course, then Quick add ▸ Cone and Quick add ▸ Cylinder. Type 1200 for the upper diameter and drag the seams in the elevation strip to set the lengths.
3. Quick add ▸ F&D head on top. The open end closes, and the head takes its neighbour's diameter.
4. Place ▸ Nozzle, pick 6″ 300# from the size picker, and click three spots on the shell. Each drop is a nozzle with the next mark (N1, N2, N3).
5. Drag N2 around the orientation wheel to 135°, and drag its projection arrow out to 300.
6. Place ▸ Manway on the lower course. The davit and hinge come with it.
7. Supports ▸ Anchor chairs ×8 on the skirt base ring. Size comes from the preset table for OD 1600.
8. Drawing ▸ Generate GA. The Drawing workspace opens on an A1 sheet with views, dimensions, the nozzle schedule, the parts list and the title block.

Today the same vessel takes about 46 panel actions in the table-based panel (T5.5). The Phase C target is 25 actions or fewer, and under 10 minutes for someone who has never used Triya. A scripted test over the control channel checks the action count.

### Starting points

**Vessel templates:** vertical drum on skirt, vertical drum on legs, horizontal drum on saddles, column with trays, jacketed reactor with agitator nozzle, knock-out drum, air receiver, spherical-head storage on lugs. **Exchanger templates** from a TEMA designation box: type `AES 600-6000` or `BEU 450-4877` and get a complete exchanger with defaults from the derived rule tables.

## 6. Pressure-vessel scope

Everything Triya builds today stays. New items are in the "Adds" column. Each component gets the same four things it gets today: an analytic-volume test, a BOM line, a drawing rule and a hostile-input test.

| Family | Today | Adds | Phase |
| --- | --- | --- | --- |
| Shell courses | Cylinders by length, ID/OD basis, thickness, CA | Plate and seam layout per course (plate widths, longitudinal seam angles with stagger, girth seams); seam lines in 3D and on the GA; nozzle-to-seam clearance check | D1 |
| Heads | 2:1 ellipsoidal, ASME F&D, Klöpper, Korbbogen, 80:10, custom torispherical, hemispherical, flat welded cover | Ellipsoidal of any ratio, straight flange on every head, flat bolted cover, conical head, true arcs on knuckles if solidcore allows | D1 |
| Cones | Bare and toriconical (knuckle at either end) | Eccentric cones (also for kettle shells), knuckles at both ends, cone-to-cylinder stiffener rings | D1 |
| Body flanges | Weld-neck pairs from tables or explicit, bolt holes | Gasket and stud bodies, girth flange pairs at any station, tapered-hub detail, B16.47 body flanges | D1 |
| Nozzles | Six frames, set-in and set-on, pads, inside projection, B36.10/B36.19M necks, WN/SO/LJ/SW/blind flanges, RF/FF/RTJ | Long weld neck and heavy barrel; multiple pads; internal pipe with elbow; true RTJ groove; lap-joint stub; couplings (3000# and 6000#); weldolet-style branch outlets; flange bolt-hole orientation; nozzle gaskets and bolting; vortex breakers; spargers | D1 |
| Manways | 20″ manway with a davit flag (no davit geometry) | Davit arm and hinge geometry, hinged cover, inspection openings, handholes | D1 |
| Jackets and coils | Limpet coil as a solid rod | Hollow half-pipe limpet coil with ends; conventional jacket with closure rings; dimple-jacket area marking | D1 |
| Skirt | Straight skirt with base ring | Conical skirt, double base ring with top ring, chairs or a continuous ring, access openings, vents, pipe sleeves, fire-proofing band | D2 |
| Legs | Pipe and angle legs, base plates | Channel and H-beam legs (upstream frame sizes), cross-bracing, leg pads, legs on heads | D2 |
| Saddles and lugs | Saddles with ribs, wear plates, base plates; bracket lugs; anchor chairs | Slotted holes on the sliding saddle, ring girders, lug pads, trunnions for lifting | D2 |
| Rings and clips | Stiffening and insulation support rings, clips, lifting lugs, trunnions | Platform and ladder clips, pipe support clips, nameplate bracket, earthing boss, davit sockets | D2 |
| Internals | None | Tray support rings and downcomer bars, demister pad with grids and support, baffles, impingement plates, inlet distributors, weirs, internal ladder rungs | D2 |
| Platforms and ladders | None | Circular platforms and caged ladders from frame members on the clips (stretch goal for D2) | D2 |
| Weights and BOM | Empty, operating and test totals with placeholders; handbook check column | Centre of gravity, lifting weight, bundle weight, plates by thickness, pipe by size, flanges, bolting and gaskets; datasheet import and export | G |

## 7. Shell-and-tube exchanger scope (TEMA)

An exchanger is a vessel with a bundle. It reuses the vessel engine for shells, heads, flanges, nozzles and saddles, and adds the TEMA parts. Its main pieces are upstream components (front head, shell, rear head, bundle), so you can hide the shell, x-ray the bundle, or slide the bundle out along its axis to check pull space.

#### Front heads

|  |  |
| --- | --- |
| A | Channel with removable cover |
| B | Bonnet (integral cover) |
| C | Channel integral with tubesheet, removable cover |
| N | Channel integral with tubesheet and shell |
| D | Special high-pressure closure (simplified forged barrel and closure plate) |

#### Rear heads

|  |  |
| --- | --- |
| L | Fixed tubesheet like A |
| M | Fixed tubesheet like B |
| N | Fixed tubesheet like N |
| P | Outside packed floating head |
| S | Floating head with backing device (split ring) |
| T | Pull-through floating head |
| U | U-tube bundle |
| W | Externally sealed floating tubesheet |

#### Shells

|  |  |
| --- | --- |
| E | One-pass shell |
| F | Two-pass shell with longitudinal baffle |
| G | Split flow |
| H | Double split flow |
| J | Divided flow |
| K | Kettle reboiler (enlarged shell, eccentric cone, weir) |
| X | Cross flow |

#### Bundle and internals

- Tubes: OD, BWG gauge or wall, straight or U, length with projections, U-bend radius per row
- Layouts at 30°, 60°, 45° and 90°; pitch; OTL; pass lanes for 1, 2, 4, 6 and 8 passes (ribbon and quadrant)
- Tube count engine, with counts per pass
- Tubesheets: stationary and floating; extended as a flange, clamped, or welded to the shell; double tubesheet option
- Pass partition plates and channel cover grooves
- Baffles: single and double segmental, no-tubes-in-window, cut %, orientation, inlet, central and outlet spacing, drain notches; support plates
- Tie rods and spacers, sealing strips, dummy tubes
- Impingement plate or rods; longitudinal baffle for F shells
- Floating head cover, split backing ring and flange; shell cover
- Expansion joint on the shell: flanged-and-flued or bellows (simplified)
- Fixed and sliding saddles; stacked exchangers with intermediate supports; vents and drains

### Tubes: three levels of detail

A 600 mm exchanger can have 700 tubes and a 1500 mm one over 3,000. Cutting thousands of holes through two tubesheets and a dozen baffles as solid booleans is slow, and much slower in the browser. So a bundle has three display levels. Drawings, tube counts and the BOM always come from the exact layout, whatever level you see.

| Level | What is solid | Use |
| --- | --- | --- |
| Envelope | Tubesheets and baffles as plain plates, the bundle as one cylinder at the OTL, tie rods | Default while editing; instant |
| Outline | The outer tube row and every tie rod, with their holes; inner tubes as a lightweight pattern | Reviews and screenshots |
| Full | Every tube, every tubesheet and baffle hole | STEP export and clash checks; runs in the background, desktop first |

### Tubesheet layout editor

A 2D canvas of the tubesheet drawn from the layout engine: OTL circle, pass-partition lanes, tie rods, the impingement zone and every tube hole. Click a hole to plug it, remove it, turn it into a tie rod or mark it dummy. The tube count, the counts per pass and the bundle weight update as you click. The same layout feeds the tubesheet drawing.

## 8. Drawings as upstream drawings

The GA becomes an upstream drawing inside the design. Triya's rule engine stops painting paper itself and instead **composes** the drawing with upstream's own drawing commands. Upstream draws the views with its exact hidden-line removal and exports PDF (with embedded, searchable text), DXF, SVG and PNG. After that you can move views, add dimensions or fix a note by hand in the Drawing workspace.

#### How the GA is composed

1. `drawing.create`, then `drawing.template.apply` with the OET A1 title block (our template re-saved as an upstream template) and `drawing.properties.set` for its fields.
2. Views: `drawing.view.base` (elevation), `drawing.view.projected` (plan or end view), `drawing.view.section` (A-A through the azimuth with the most nozzles), and `drawing.view.detail` for nozzle and support details.
3. Annotation: Triya's rules pick each dimension and its lane, then place it with `drawing.dimension.add` or `drawing.dimension.chain` on model references. Marks go on as `drawing.balloon.add`, plus centre lines, notes and `drawing.weld` symbols.
4. Tables: nozzle schedule, design data (entered values only, nothing calculated) and TEMA data via `drawing.table.add`; `drawing.parts_list` for the BOM; `drawing.revision.add`.
5. Diagrams the solid can't show well (the nozzle orientation diagram, the tubesheet layout with thousands of holes) are drawn as sheet sketches straight from the analytic model, so they're instant and exact.
6. `vessel.ga.update` re-runs the rules and replaces only what Triya generated. Anything you added by hand stays.

#### Sheets in the set

| Sheet | Phase |
| --- | --- |
| Vessel GA (elevation, plan, section A-A, schedule, data, BOM, notes) | F1 |
| Nozzle orientation diagram | F1 |
| Exchanger GA and setting plan (saddle bolt holes, pull space) | F2 |
| Tubesheet layout (holes, passes, tie rods, counts) | F2 |
| Baffle and support plate drawing | F2 |
| Nozzle details (neck, pad, flange, weld symbol) | F2 |
| Skirt, base ring and chair details; saddle details | F2 |
| Bundle drawing | F2 |

Our own SVG, DXF and PDF writers stay until a parity check against today's golden files passes element by element. Then they're deleted, and the goldens move to the new path.

## 9. Architecture after the overhaul

| Crate or app | Layer | Role |
| --- | --- | --- |
| triya-brand | standalone | Name, ids, URLs, mark (unchanged) |
| triya-stdlib | L0 | Standards and rule tables with provenance; adds tubes, gaskets, fittings, TEMA defaults, frame sizes |
| triya-shapes new | L1 | Pure analytic geometry, with no engine: surfaces of revolution, ray picks to (element, z, θ), envelopes and clash tests, seam layouts, tube layout engine |
| triya-vessel | L4 (after engine) | Model 1.0, evaluator, command plan, incremental regenerate, `vessel.*` commands |
| triya-hx new | L4 (after triya-vessel) | TEMA designation, exchanger parts and bundle, `hx.*` commands |
| triya-ga new, from triya-drawing | L4 (after triya-hx) | Drawing rules that compose upstream drawings; analytic diagrams as sheet sketches; `vessel.ga.*` |
| triya-ui | L5 (after ui-egui) | Vessel workspace: tree, inspector, strip, wheel, place tools, handles, grids, tubesheet editor, checks |
| apps: triya, triya-web, triya-cli | exempt | Shells that register Triya's commands and draw Triya's workspace |

#### Data and saving

One model, `triya.vessel/1.0`. It holds the vessel and, for an exchanger, an `exchanger` block. Old `0.1` documents upgrade automatically when they open. The model is saved in the design container's plugin data (`Document.plugin_data["triya/model.json"]`), which upstream keeps untouched whether the plugin is installed or not. That lifts the 256 KiB metadata cap and the chunking. A small marker stays in metadata. A design saved as plain JSON (no container) falls back to today's metadata chunks, up to their cap.

#### Regenerate

Each element and attachment gets a fingerprint of its resolved inputs. A change rebuilds only the parts whose fingerprint changed, plus the host bodies they join. Work runs off the window thread (a scratch session, then accept), and in the browser it runs in the app's compute worker. Provisional target for one nozzle edit on vessel A: under 1 s on desktop and under 3 s in Chrome. Phase A measures the real numbers.

#### Commands

`vessel.*` stays the namespace for everything a vessel and an exchanger share. New: `vessel.place`, `vessel.move`, `vessel.copy`, `vessel.pattern`, `vessel.mirror`, `vessel.renumber`, `vessel.template.new`, `vessel.check`, `vessel.ga.generate` and `vessel.ga.update`. Exchanger-only commands go under `hx.*`: `hx.new {designation}`, `hx.bundle.set`, `hx.layout`, `hx.tube.set`, `hx.baffles.set` and `hx.lod`. Every command gets input and output schemas (upstream now requires them) and goes in Triya's hostile-input test.

#### Seams

Today: 22 rows in PATCHES.md. Expected after Phase A: about the same, with the app-bar seams rewritten. The Vessel workspace needs a few more lines in `ui-egui/src/workspace.rs` (a tab list and a match arm in `enter`). Phase A sizes this exactly and writes the upstream proposal for a native workspace hook, which would remove those lines.

## 10. Phases, one thread each

Every thread starts from `triya/PROGRESS.md`, this plan and the previous thread's handoff note. It ends with merged PRs, PROGRESS rows, a handoff note, screenshots in project files, and a one-line memory update. The task IDs below go into commit messages and PROGRESS.md.

### A · Upgrade Triya to SolidCraft 0.53

After **none** · owns **whole repo** · 2 to 4 thread-days

- A.1 Merge v0.53.0 with a merge commit; resolve the 10 conflicts; re-place seams 1 to 22 (rewrite 16 to 19 for the new app bar); regenerate Cargo.lock; refresh both seam patches; whitelist base becomes v0.53.0.
- A.2 Fix Triya crates against the new APIs (§4: 2 errors in triya-drawing, 9 or more in triya-ui). triya-cli calls `solidcraft_cli::run` after registering.
- A.3 Rename the colliding commands to `vessel.ga.generate` and `vessel.ga.export`, with aliases (T4).
- A.4 Clay on new installs, fixed light mode; saved preferences kept. Test: a first start paints Clay tokens.
- A.5 Kernel re-baseline: every Triya geometry and reference-vessel test on solidcore, with a table of volume error and time against v0.25.1. Try true knuckle arcs, nozzle joins on by default, and fillets on a nozzle-to-shell edge. Update `kernel-cases/`.
- A.6 Web: re-merge the copied web shell, measure wasm (raw, gzip, brotli), move wasm to R2, time vessel A in Chrome (shell only, and with nozzles).
- A.7 CI: Triya CI's upstream-gates job picks up 0.53's new gates (mesh-decisions, app-geometry, skills); the round trip opens our designs in unmodified v0.53.0.
- A.8 Spikes, each with a decision record: Vessel workspace seam count (T5); `plugin_data` round trip in unmodified upstream (T2); each upstream drawing command F1 needs, checked as existing and working in v0.53.0.

**Exit:** Every existing Triya test green on 0.53; vessels A, B and C regenerate; the GA still exports (old path); ADR-0002 amendment 3; screenshots in `screenshots/upgrade-0.53/`.

### B · Build the equipment model 1.0

After **A** · owns **triya-vessel, triya-shapes, triya-stdlib** · 3 to 4 thread-days

- B.1 Schema `triya.vessel/1.0`: ids, marks, units, the exchanger block (empty for now), templates; migration from 0.1; checked-in JSON schema.
- B.2 Storage in plugin data plus metadata marker and plain-JSON fallback; ADR-0005 amendment.
- B.3 New crate `triya-shapes`: ray to (element, z, θ) on any shell or head; attachment envelopes; clash and clearance tests; seam positions.
- B.4 Incremental regenerate: a dependency graph of parts, fingerprints, rebuilding only what changed, cancel, progress; runs in the web compute worker.
- B.5 Commands with schemas: `vessel.place`, `move`, `copy`, `pattern`, `mirror`, `renumber`, `template.new`, `check`.
- B.6 Hostile-input and fuzz tests extended to every new command and the migration.

**Exit:** One nozzle moved on vessel A rebuilds only its host; times against the provisional targets recorded; 0.1 designs open and upgrade; fuzz 10,000 cases with 0 panics.

### C · Build the vessel workspace

After **B** · owns **triya-ui, app shells** · 5 to 7 thread-days, 2 or 3 PRs · **owner gate**

- C.1 Workspace frame: tabs, component tree, inspector with source badges, quick-add bar, units switch; seams per the A.8 decision.
- C.2 Elevation strip and orientation wheel with drag editing and snapping.
- C.3 3D place tool with ghost preview; handles for elevation, azimuth, projection and tilt; Ctrl-drag copy; pattern; mark labels; x-ray toggle.
- C.4 Templates gallery and new-vessel wizard; nozzle schedule grid with paste from Excel; live checks panel; keyboard map.
- C.5 Usability test: vessel A from a template in 25 actions or fewer, scripted over the control channel; a recorded walkthrough.

**Exit:** C.5 passes on desktop and web; screenshots and a recording for your review (owner gate).

### D1 · Detail vessel shells and nozzles

After **B** · owns **triya-vessel, triya-stdlib** · 4 to 5 thread-days

- D1.1 Shell plate and seam layout, with the nozzle-to-seam check.
- D1.2 Head variants, straight flanges, flat bolted cover, eccentric cones, knuckles at both ends.
- D1.3 Body flanges with gaskets and studs; girth flanges anywhere.
- D1.4 Nozzle types: LWN, heavy barrel, couplings, branch outlets, internal pipe, multiple pads, RTJ groove, lap-joint stub, bolting, vortex breakers, spargers.
- D1.5 Manway davit and hinge geometry, handholes.
- D1.6 Hollow half-pipe limpet coil and conventional jacket.
- D1.7 New stdlib tables (gaskets, couplings, branch outlets) under the two-source rule.

**Exit:** Each new component has its volume test, BOM line, drawing rule and hostile test; vessel A rebuilt with every new nozzle type.

### F1 · Generate the vessel GA in the Drawing workspace

After **B** · owns **triya-ga** · 4 to 5 thread-days · **owner gate**

- F1.1 `triya-ga` crate from triya-drawing's rules; the OET A1 title block as an upstream template.
- F1.2 Views, dimensions, balloons, notes and weld symbols on upstream records; the orientation diagram as a sheet sketch.
- F1.3 Nozzle schedule, design data and revision tables; parts list.
- F1.4 `vessel.ga.update` keeps hand edits; one undo step.
- F1.5 Parity check against today's goldens for vessels A, B and C; then the old plotters are deleted.
- F1.6 PDF and DXF through upstream export, on desktop and web.

**Exit:** The GA for vessels A, B and C opens in the Drawing workspace and exports PDF and DXF; PDFs for your review (owner gate).

### D2 · Detail supports, internals and attachments

After **D1** · owns **triya-vessel, triya-stdlib** · 4 to 5 thread-days

- D2.1 Skirt variants, double base ring, openings, vents, fire-proofing.
- D2.2 Channel and H-beam legs on upstream frame sizes; bracing.
- D2.3 Saddle slots, ring girders, trunnions, lug pads.
- D2.4 Internals: tray rings, demister, baffles, distributors, weirs.
- D2.5 Clips, nameplate, earthing boss; platforms and ladders as a stretch goal.

**Exit:** Every new kind is placeable from the workspace and appears on the GA.

### E1 · Model TEMA shell-and-tube exchangers

After **D1** · owns **triya-hx** · 5 to 6 thread-days

- E1.1 Crate `triya-hx`; designation parser; `hx.new {designation, size}`.
- E1.2 Front heads A, B, C, N, D; rear heads L, M, N, P, S, T, U, W; shells E, F, G, H, J, K, X.
- E1.3 Tubesheets (every attachment style, double tubesheet), pass partitions, floating head parts, U-bends.
- E1.4 Expansion joints, kettle shell with weir, stacked units, saddles, nozzles through the vessel engine.
- E1.5 Components for front, shell, rear and bundle; bundle pull on a slider joint with a clearance check.

**Exit:** One reference exchanger per rear-head type (8) regenerates with volumes within 0.1 % of closed forms.

### E2 · Lay out tube bundles

After **E1, C** · owns **triya-hx, triya-shapes, triya-ui (bundle pages)** · 5 to 6 thread-days

- E2.1 Layout engine: pitch, angle, OTL, pass lanes, tie rods, impingement zone; tube count.
- E2.2 Baffles and support plates, sealing strips, dummy tubes, spacers.
- E2.3 Tubesheet editor canvas (plug, remove, tie rod, dummy).
- E2.4 Three levels of detail; a full bundle of 2,000 tubes builds in the background.
- E2.5 Bundle BOM: tube length, count, weight.

**Exit:** Tube counts match hand-counted layouts for the reference cases; the level switch is instant; Full detail measured.

### F2 · Draw exchangers and detail sheets

After **E2, F1** · owns **triya-ga** · 4 thread-days

- F2.1 Exchanger GA and setting plan.
- F2.2 Tubesheet layout, baffle and support plate, and bundle drawings.
- F2.3 Nozzle, skirt, chair and saddle detail sheets.
- F2.4 Whole set as one PDF; sheet numbering and drawing list.

**Exit:** Full set for one vessel and one exchanger, exported and reviewed in screenshots.

### G · Weights, datasheets and reports

After **D2, E2** · owns **triya-vessel, triya-hx** · 3 thread-days

- G.1 Weights and centre of gravity: empty, operating, test, lifting, bundle.
- G.2 MTO: plates by thickness, pipe by size, flanges, bolting, gaskets; CSV and XLSX.
- G.3 Datasheet import (JSON, CSV, pasted Excel) and export; STEP per component.

**Exit:** Weights within 2 % of the handbook column; an imported datasheet rebuilds vessel A.

### H · Ship Triya 2.0

After **all** · owns **apps, CI, docs** · 3 thread-days · **owner gate**

- H.1 Browser performance pass; Cloudflare with R2; offline PWA check.
- H.2 Sample library: 10 vessels and 8 exchangers; tutorials with recordings.
- H.3 README, limitations with numbers, upstream round trip; release tag `triya-v0.2.0` when you approve it (owner gate).

**Exit:** Live web app, tagged release, samples and docs.

## 11. Handoff between threads

- **Brief in:** the coordinator starts each thread with this plan's link, the phase's task list, and the previous thread's handoff note pasted in full.
- **Handoff out:** `triya/docs/handoff/<phase>.md` in the repo with what was done, the measured numbers (volumes, timings, sizes), open items, traps found in upstream, and the exact next step.
- **Branches:** one designated branch per thread. PRs are squash-merged, except the upstream merge in Phase A, which uses a merge commit.
- **Gates in every thread:** Triya crates' tests, the seam whitelist against v0.53.0, the wasm build, the upstream round trip (the design opens in unmodified v0.53.0), and a screenshot looked at for any UI change.
- **Parallel threads** own separate crates: in wave 3, C owns `triya-ui`, D1 owns `triya-vessel` and F1 owns `triya-ga`. A change another thread owns goes to that thread as a message, not as an edit.
- **Owner gates (red):** after C, you review the workspace UX, from screenshots and a recording. After F1, you review the GA drawing's look. At H, you approve the release tag.

## 12. Risks

| Risk | Mitigation |
| --- | --- |
| Some upstream drawing commands may not do what the GA needs yet | A.8 checks each one on v0.53.0. Anything missing is drawn as a sheet sketch, and we write an upstream proposal for it. |
| Curved booleans on solidcore are slow in wasm | Incremental regenerate, the compute worker, levels of detail, and the analytic previews. |
| wasm grows past the hosting limits | R2 with brotli (T10); size measured in A.6 and H.1. |
| Seams multiply with the workspace | A cap of about 10 extra lines (T5) and an upstream proposal for a native workspace hook. |
| Standard tables are copyrighted | The two-source rule, derived defaults labelled as such, and private import. |
| Parallel threads edit the same files | Crate ownership per thread; cross-crate changes go as messages. |
| Upstream moves fast | Stay on the tag; merge a new tag only when you ask. |
| New UI strings are English only | Five upstream catalogs are complete. Triya strings stay English, with translations as a later task. |

## 13. Out of scope

Design calculations of any kind (ASME VIII thickness, MAWP, reinforcement, wind or seismic, TEMA mechanical design, thermal sizing), FEA and meshing, hairpin, double-pipe and air-cooled exchangers, plate exchangers, piping beyond the nozzle flange, and storage tanks to API 650. The rule tables give geometric defaults only (for example, a typical tie-rod count for a shell size), and the UI labels them "derived defaults, not a code check". Copyrighted standard text and tables (ASME, TEMA, EIL) are never committed. Company or licensed tables come in through the private import that already exists.