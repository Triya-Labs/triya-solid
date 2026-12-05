# Triya CAD 3D

Parametric 3D CAD in the browser for pressure vessels and TEMA shell-and-tube heat exchangers:
a vessel and exchanger modeller (shells, heads, cones, flanges, nozzles with ASME B16.5/B16.47
flanges, skirts, saddles, legs, lugs, internals, platforms; exchangers from a designation such as
`AES 600-4000`, with their tube bundles), drawing sets, weights and material take-offs. Part of
[Open Engineering Tools](https://openengtools.com). Installable PWA, works offline, no login, no
cookies. Geometry only: Triya does no code calculation.

> **Based on [SolidCraft](https://github.com/tangency-labs/solidcraft) v0.55.0**, © SolidCraft
> contributors, MIT OR Apache-2.0. Triya CAD 3D is an independent project and is not affiliated
> with or endorsed by the SolidCraft project. See [NOTICE](NOTICE).

**Release:** 0.2.0 (Triya 2.0), [release notes](triya/docs/releases/v0.2.0.md),
[limitations with numbers](triya/docs/limitations.md). Work in progress and decisions:
[`triya/PROGRESS.md`](triya/PROGRESS.md).

![The Vessel workspace: component tree, 3D view, inspector, elevation strip and orientation wheel](triya/docs/img/phase-c-workspace.png)

![The generated GA sheet of reference vessel A (A1)](triya/docs/img/vessel-a-ga.png)

## What you get
- Everything SolidCraft 0.53 does: sketcher with constraints, parametric timeline, extrude /
  revolve / sweep / loft / shell / fillet / patterns / assemblies, drawings, STEP AP242 & IGES
  I/O, MCP server for AI agents, desktop and web.
- **Vessel workspace** (VESSEL tab): component tree, an inspector that says where each value
  comes from (typed, inherited, derived, a table and how well it is verified), an elevation strip
  with draggable seams and nozzles, an orientation wheel, place tools with handles in the 3D view,
  live geometric checks, a nozzle schedule you paste from a spreadsheet. Regeneration is
  incremental. Every dimension is also a named user parameter (`V<vessel>_<element>_<field>`).
- **Vessels in detail**: every common head, cones with knuckles, body flange pairs with gaskets
  and studs, bolted covers; nozzles in six frames with every common neck, pads, handholes,
  spargers; skirts with openings and fire-proofing, saddles, legs with bracing, brackets, lugs,
  trunnions, jackets, limpet coils; trays, demisters, baffles, weirs; nameplates, platforms,
  ladders.
- **TEMA shell-and-tube exchangers**: type `AES 600-4000` (fronts A B C N D, shells E F G H J K X,
  rears L M N P S T U W) and get the heads, shell, tubesheets, bundle, baffles, tie rods, nozzles
  and saddles; a tubesheet editor, three levels of detail, and a bundle you can pull.
- **Drawing sets** as editable SolidCraft drawings that follow your changes: GA, nozzle
  orientation, setting plan, tubesheet layout, baffles, bundle, nozzle and support details; PDF,
  DXF, SVG and PNG.
- **Weights and data**: empty, operating, test, lifting and bundle weights with centres of
  gravity; material take-off and datasheets to Excel and CSV (datasheets read back); STEP per
  component.
- **Samples and templates**: ten sample vessels, eight sample exchangers, eight vessel templates.
- **Agent-friendly**: everything is a command reachable from scripts, the CLI and MCP
  (`vessel.sample.open`, `vessel.regenerate`, `vessel.ga.generate`, `vessel.weights`, `hx.new`, …).
  Run `triya-cli commands` for the full list.

## Quick start
**Web:** the app runs on Cloudflare (setup: [`triya/docs/cloudflare.md`](triya/docs/cloudflare.md));
open `…/app/`, then install it from the address bar; it works offline after the first load.
`…/app/?sample=hx-aes&regenerate` opens and builds a sample (ids in
[tutorial 4](triya/docs/tutorials/04-samples-and-scripts.md)).

**Learn it:** four short [tutorials](triya/docs/tutorials/README.md): your first vessel, an
exchanger from its designation, drawings and exports, samples and scripts.

**Build it yourself:**
```bash
rustup target add wasm32-unknown-unknown && cargo install trunk --version 0.21.14 --locked
cd triya/apps/triya-web && trunk serve        # http://127.0.0.1:8782
cargo run --release -p triya                  # desktop app
```
Headless: `cargo run -p triya-cli -- run triya/crates/triya-vessel/examples/vessel-a-shell.json --out vessel.step`
(`triya-cli` is upstream's CLI with the `vessel.*` and `hx.*` commands registered). For AI
agents: `cargo run -p triya-cli -- mcp` (MCP server on stdio, reports itself as `triya-cad-3d`).

## Repository layout
Upstream SolidCraft lives in `crates/`, `apps/`, `xtask/`, … and is modified only at the small
seams listed in [`triya/patches/PATCHES.md`](triya/patches/PATCHES.md). Everything Triya adds is
under [`triya/`](triya/): crates `triya-brand`, `triya-stdlib` (standard tables), `triya-shapes`
(analytic shapes), `triya-vessel` (the vessel model and engine), `triya-hx` (exchangers),
`triya-drawing` and `triya-ga` (drawings), `triya-ui` (the workspace); apps `triya-web` (PWA),
`triya` (desktop), `triya-cli` (headless + MCP); the Cloudflare Worker in `triya/cloudflare`; plan,
ADRs and docs. Read [`triya/ARCHITECTURE.md`](triya/ARCHITECTURE.md) first.

## Limitations
In short (numbers in [`triya/docs/limitations.md`](triya/docs/limitations.md)):
- **No code calculations** and no compliance verdicts; derived defaults are proportions, not
  checks. No proprietary standard tables: import your own.
- **The browser holds its window while it regenerates** (vessel A with joined nozzles: about
  25 s in Chrome, 14 s on the desktop, which regenerates in the background). Untick *Join
  nozzles* for a quicker look.
- **No modelled welds** (drawn on the sheet); a nozzle whose boolean fails is kept as a separate,
  flagged body.
- DXF dimensions are exploded into lines and text. UI strings are English only.

## FAQ
**Why are files `.sc` (SolidCraft's extension; `.solidcraft` still opens)?** On purpose: a design saved by Triya opens in unmodified SolidCraft
with all its geometry (the vessel is built from ordinary sketches and features; the vessel model
rides along in the file's plugin data), and SolidCraft's designs open in Triya. Checked by
`triya/ci/upstream-roundtrip.sh`.

**Can I edit the geometry by hand?** Yes, it is an ordinary parametric timeline. Regenerate
replaces only the features the last regeneration made (the `Vessel <id>` folder).

## Brand assets
The Triya mark is drawn in code (`triya/crates/triya-brand/src/mark.rs`); the web icons are exports
of it, each with a row in [`ATTRIBUTION.md`](ATTRIBUTION.md). No SolidCraft or third-party artwork is
used for Triya's branding. The screenshots in `triya/docs/img/` are of Triya itself.

## Licence and attribution
MIT OR Apache-2.0, at your option — both for the upstream code and for Triya's additions.
Triya CAD 3D is based on SolidCraft v0.55.0 (© SolidCraft contributors, MIT OR Apache-2.0); see
[NOTICE](NOTICE). Every asset and data table has a row in [`ATTRIBUTION.md`](ATTRIBUTION.md)
(source, licence, what was derived); third-party crate licences are in `THIRD-PARTY-LICENSES.txt`.
No GPL/LGPL/AGPL code is used, and nothing comes from commercial CAD products. Data
tables carry per-row provenance; verify against the current standard edition before use. This
software performs no pressure-vessel code calculations and prints no compliance verdicts.
