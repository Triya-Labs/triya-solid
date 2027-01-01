<div align="center">

<img src="triya/apps/triya-web/icons/192x192/in.openengtools.triya.png" width="96" height="96" alt="Triya Solid">

# Triya Solid

**Parametric 3D CAD for pressure vessels and shell-and-tube heat exchangers, in your browser.**

Model a vessel or a TEMA exchanger from a few numbers, edit it like any parametric part, and
get the general-arrangement drawing set, weights and material take-off from the same model.
Free and open source. No install, no login, works offline.

[![Open Triya Solid](https://img.shields.io/badge/Open-Triya%20Solid-b4532a?style=for-the-badge)](https://triya-solid.openengtools.com/)

[![Triya CI](https://github.com/Triya-Labs/triya-solid/actions/workflows/triya-ci.yml/badge.svg?branch=main)](https://github.com/Triya-Labs/triya-solid/actions/workflows/triya-ci.yml)
[![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue)](#licence-and-attribution)
[![Latest release](https://img.shields.io/github/v/release/Triya-Labs/triya-solid?include_prereleases&label=release)](https://github.com/Triya-Labs/triya-solid/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-dea584)](https://www.rust-lang.org/)

[**Open the app**](https://triya-solid.openengtools.com/) ·
[Website](https://triya-solid.openengtools.com/) ·
[Tutorials](triya/docs/tutorials/README.md) ·
[Limitations](triya/docs/limitations.md) ·
[Report a bug](https://github.com/Triya-Labs/triya-solid/issues/new)

</div>

![The Vessel workspace: component tree, 3D view, inspector, elevation strip and orientation wheel](triya/docs/img/phase-c-workspace.png)

> **Triya Solid is in beta.** Read the [release notes](triya/docs/releases/v0.4.0-beta.md) and the
> [known limits](triya/docs/limitations.md), check results before you rely on them, and
> [tell us what breaks](https://github.com/Triya-Labs/triya-solid/issues/new).

## Why Triya Solid

Drafting a pressure vessel or an exchanger in a general-purpose CAD tool means rebuilding the
same shells, heads, nozzles and supports by hand, then drawing the GA separately and keeping both
in step. Triya Solid knows what a vessel is made of: you describe it as a stack of courses, heads
and attachments, and it builds the solid model, the drawings and the tables from that one
description. Change the diameter and everything follows.

It is a full parametric CAD system underneath, so anything Triya does not model yet you can add
with ordinary sketches and features.

## Features

| | |
| --- | --- |
| **Vessels** | Shells, cones with knuckles, every common head, body flange pairs with gaskets and studs, bolted covers. Nozzles at any angle on any shell, head or cone, with ASME B16.5 / B16.47 and EN 1092-1 flanges, pads, elbows, studding outlets, nozzles on nozzles, round and elliptical manways, and a section picture while you edit. Skirts with openings and fire-proofing, saddles, legs with bracing, brackets, lugs, trunnions, jackets and limpet coils. Trays, demisters, baffles, weirs, nameplates, platforms and ladders. |
| **Heat exchangers** | Type a TEMA designation such as `AES 600-4000` (front heads A B C N D, shells E F G H J K X, rear heads L M N P S T U W) and get the heads, shell, tubesheets, tube bundle, baffles, tie rods, nozzles and saddles. Tubesheet layout editor, three levels of detail, and a bundle you can pull. |
| **Vessel workspace** | Component tree, an inspector that shows where each value comes from (typed, inherited, derived, or a table and how well it is verified), an elevation strip with draggable seams and nozzles, an orientation wheel, place tools with handles in the 3D view, live geometric checks, and a nozzle schedule you paste from a spreadsheet. Regeneration is incremental. |
| **Drawing sets** | General arrangement, nozzle orientation, setting plan, tubesheet layout, baffles, bundle, nozzle and support details, as editable drawings that follow your changes. Export to PDF, DXF, SVG and PNG. |
| **Weights and data** | Empty, operating, test, lifting and bundle weights with centres of gravity. Each part listed in its own material, from a library of ASME names. Material take-off and datasheets to Excel and CSV (datasheets read back in). STEP per component. |
| **General CAD** | Constraint sketcher, parametric timeline, extrude, revolve, sweep, loft, shell, fillet, patterns and assemblies, STEP AP242 and IGES import and export. Every dimension of a vessel is also a named parameter (`V<vessel>_<element>_<field>`). |
| **Automation** | Everything is a command, reachable from scripts, the command line and the MCP server for AI agents (`vessel.regenerate`, `vessel.ga.generate`, `vessel.weights`, `hx.new`, …). |
| **Samples** | Six examples on the Start page, one click each; in all eleven sample vessels, eight sample exchangers and eight vessel templates to start from. |

![The generated GA sheet of reference vessel A (A1)](triya/docs/img/vessel-a-ga.png)

## Get started

### In the browser

Open **[triya-solid.openengtools.com](https://triya-solid.openengtools.com/)**. The first
start downloads about 66 MB; after that the app starts from your browser's copy and works offline.
Use *Install* in the address bar to give it its own window.

Try a sample straight away:
[vertical vessel on a skirt](https://triya-solid.openengtools.com/?sample=vessel-a&regenerate),
[horizontal drum on saddles](https://triya-solid.openengtools.com/?sample=vessel-b&regenerate),
[AES exchanger](https://triya-solid.openengtools.com/?sample=hx-aes&regenerate).
Chrome, Edge and other browsers with WebGPU or WebGL2 are supported.

### Learn it

Four short tutorials (10 to 20 minutes each; screen recordings come with each GitHub release):

1. [Your first vessel](triya/docs/tutorials/01-first-vessel.md)
2. [An exchanger from its designation](triya/docs/tutorials/02-exchanger.md)
3. [Drawings and exports](triya/docs/tutorials/03-drawings-and-exports.md)
4. [Samples and scripts](triya/docs/tutorials/04-samples-and-scripts.md)

### Desktop app and command line

Build from source with Rust (the toolchain is pinned in `rust-toolchain.toml`):

```bash
cargo run --release -p triya        # desktop app
```

Headless, for scripts and batch work:

```bash
cargo run -p triya-cli -- run triya/crates/triya-vessel/examples/vessel-a-shell.json --out vessel.step
cargo run -p triya-cli -- commands  # every command, including vessel.* and hx.*
```

For AI agents, `cargo run -p triya-cli -- mcp` starts an MCP server on stdio (it reports itself
as `triya-solid`); point your agent at it and ask for a vessel in words.

### Run the web app locally

```bash
rustup target add wasm32-unknown-unknown && cargo install trunk --version 0.21.14 --locked
cd triya/apps/triya-web && trunk serve     # http://127.0.0.1:8782
```

## Scope and limitations

Triya Solid models **geometry only**. It does no pressure-vessel code calculation (thickness,
MAWP, reinforcement, wind or seismic) and gives no compliance verdict; derived defaults are
proportions, not checks. Check every design with your own calculation tools. Flange and pipe
tables carry per-row provenance and a verification level; verify against the current edition of
the standard before use. No proprietary standard tables are shipped: import your own.

Known limits, with numbers, are in [`triya/docs/limitations.md`](triya/docs/limitations.md). In
short: a large vessel with joined nozzles takes about 25 seconds to regenerate in the browser (in the
background), a drawing set holds the tab for 20 seconds to a minute, weld beads in 3D are for display only,
a nozzle whose boolean fails is kept as a separate flagged body, and the interface is in English.

## FAQ

**What file format does it save?** Designs are `.sc` files, the format of SolidCraft, the CAD
system Triya Solid is built on. A design saved by Triya opens in unmodified SolidCraft with all its
geometry (the vessel is built from ordinary sketches and features, and the vessel model rides
along in the file), and SolidCraft designs open in Triya. CI checks the round trip.

**Can I edit the geometry by hand?** Yes. It is an ordinary parametric timeline; regenerating the
vessel replaces only the features the vessel built (the `Vessel <id>` folder).

**Is my data uploaded anywhere?** No. The web app runs entirely in your browser and stores
designs locally; there is no account, no server-side processing and no cookies.

## Contributing

Bug reports and ideas are welcome in [Issues](https://github.com/Triya-Labs/triya-solid/issues).
For code, read [`triya/ARCHITECTURE.md`](triya/ARCHITECTURE.md) first.

The repository is a fork of SolidCraft with an overlay. Upstream SolidCraft lives in `crates/`,
`apps/`, `xtask/`, … and is changed only at the small seams listed in
[`triya/patches/PATCHES.md`](triya/patches/PATCHES.md). Everything Triya adds is under
[`triya/`](triya/):

| Path | What it is |
| --- | --- |
| `triya/crates/triya-vessel` | the vessel model and the engine that turns it into commands |
| `triya/crates/triya-hx` | TEMA shell-and-tube exchangers and tube bundles |
| `triya/crates/triya-stdlib` | standard tables (flanges, pipe, heads) with provenance |
| `triya/crates/triya-shapes` | analytic shapes, picks and clash tests |
| `triya/crates/triya-drawing`, `triya-ga` | drawing model and the GA drawing set |
| `triya/crates/triya-ui` | the Vessel workspace |
| `triya/crates/triya-brand` | name, identifiers and attribution |
| `triya/apps/triya-web`, `triya`, `triya-cli` | web app (PWA), desktop app, command line and MCP |
| `triya/cloudflare` | the Worker that serves the web app |

Rules for changes (and for AI agents working here) are in [`triya/CLAUDE.md`](triya/CLAUDE.md)
and [`triya/AGENTS.md`](triya/AGENTS.md); decisions are recorded as ADRs in
[`triya/adr/`](triya/adr/) and progress in [`triya/PROGRESS.md`](triya/PROGRESS.md).

## Licence and attribution

Triya Solid is licensed under **MIT OR Apache-2.0**, at your option, both for the upstream code
and for Triya's additions.

Triya Solid is based on [SolidCraft](https://github.com/tangency-labs/solidcraft) v0.78.0 (© SolidCraft
contributors, MIT OR Apache-2.0). It is an independent project of
[Open Engineering Tools](https://openengtools.com) and is not affiliated with or endorsed by the
SolidCraft project; see [NOTICE](NOTICE). SolidCraft's logo and interface icons are under the
SolidCraft Brand Licence and are not part of Triya Solid builds: Triya's mark is drawn in code and
its icons are its own or from Tabler Icons (MIT).

Every asset and data table has a row in [`ATTRIBUTION.md`](ATTRIBUTION.md) (source, licence, what
was derived); third-party crate licences are in `THIRD-PARTY-LICENSES.txt`. No GPL, LGPL or AGPL
code is used, and nothing comes from commercial CAD products.
