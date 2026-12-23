# Triya Solid overlay

Triya Solid is a downstream fork of [SolidCraft](https://github.com/tangency-labs/solidcraft)
(v0.69.1, commit `a8f497e`, MIT OR Apache-2.0, © SolidCraft contributors; not affiliated with the
SolidCraft project), published by Open Engineering Tools (https://openengtools.com).

Everything of Triya's lives under `triya/`; upstream is touched only at the seams listed in
`patches/PATCHES.md`, each marked `// Modified by Triya Solid`. Upstream's rules apply
unchanged (`CLAUDE.md`, `AGENTS.md`, `CONTRIBUTING.md`): no panics outside tests, everything is a
command, the UI is thin, `cargo xtask layers` passes, wasm32 builds.

## Crates (all `MIT OR Apache-2.0`)

| crate | layer | what |
|---|---|---|
| `crates/triya-brand` | L0 standalone | product name, ids, version, upstream attribution (`about_text()`) |
| `crates/triya-stdlib` | L0 | typed flange / pipe-schedule / head-preset rows, `StandardRef`, `TableSet` JSON loader, head depth formulas, support presets; `data/*.json` are ASME B16.5/B16.47/B36.10M/B36.19M tables with per-row `source` and `verified` (`docs/standards-library.md`) |
| `crates/triya-shapes` | L1 | analytic shapes of the vessel (profiles, ray picks) for the workspace's fast feedback |
| `crates/triya-vessel` | L4 (beside engine) | `VesselDoc` model (`triya.vessel/1.0`), `resolve()` → axial stations, `plan()` → engine command calls, the `vessel.*` commands, weights, take-off, datasheets, templates and the sample library (`samples/`) |
| `crates/triya-hx` | L4 | TEMA shell-and-tube exchangers on the vessel engine: designation, derived defaults, stack composer, parts, tube layout and bundles, the `hx.*` commands |
| `crates/triya-drawing` | L4 | the analytic GA sheet model (views, dimensions, tables, title block) and the `Plotter` trait |
| `crates/triya-ga` | L4 | composes the drawing set as an upstream drawing through `drawing.*` commands; the `vessel.ga.*` commands |
| `crates/triya-ui` | L5 (beside ui-egui) | `register()` the commands and the product name, the Vessel workspace (tree, inspector, strip, wheel, place tools, gallery, schedule, bundle, drawing, weights), the About window |
| `apps/triya-cli` | app | upstream's `solidcraft-cli` source compiled with `vessel.*` and `hx.*` registered first; `run`, `eval`, `snapshot`, `commands`, `mcp`, … all know them |
| `apps/triya-web` | app | copy of `apps/solidcraft-web` with Triya branding and the overlay wired in; it is the site root (`_redirects` sends the old `/app/` there) |
| `apps/triya` | app | the desktop shell |
| `cloudflare/` | own workspace | the Cloudflare Worker that serves the wasm from R2 (`docs/cloudflare.md`) |

## Commands

`vessel.*`, `hx.*` and `vessel.ga.*` on the `VESSEL` tab (panels CREATE, INSERT, MODIFY,
INSPECT); `triya-cli commands` lists them with their parameters, and the release notes
(`docs/releases/v0.2.0.md`, "Commands") group them. The vessel model (`triya.vessel/1.0`,
`docs/vessel-schema.md`) lives in the design's plugin data (`triya/model.json`, with a marker in
the metadata), so it is saved in the `.sc` file and takes part in undo without a design-format
change. `vessel.regenerate` plans native commands (sketch → revolve → extrude cut/join → pattern),
rebuilds only what changed, and runs as **one undo step**.

## Build

```sh
export CARGO_TARGET_DIR=$PWD/target
cargo check -p triya-brand -p triya-stdlib -p triya-vessel -p triya-hx -p triya-drawing -p triya-ga -p triya-ui -p triya-web --profile ci
cargo test  -p triya-brand -p triya-stdlib -p triya-vessel -p triya-hx -p triya-drawing -p triya-ga -p triya-ui --profile ci
cargo xtask layers
cargo run -p triya-cli -- run triya/crates/triya-vessel/examples/cylinder.json --out /tmp/cyl.step
cd triya/apps/triya-web && trunk serve --release        # browser build (wasm32)
bash triya/ci/upstream-roundtrip.sh                    # a Triya design opens in unmodified v0.69.1
cargo check -p triya-vessel --target wasm32-unknown-unknown   # the wasm gate for the lower crates
```

## Desktop app

`triya/apps/triya` (`cargo run -p triya -- [--sample] [--control PORT] [files…]`) is a thin shell
around upstream's `SolveApp`, not a copy of the ~2,700-line `apps/solidcraft`. It registers the
`vessel.*` commands, draws the Vessel panel and Triya's About window around `app.ui`, uses the
Triya title, icon, app id and settings folder, never checks for SolidCraft updates, and compiles
upstream's control server (`apps/solidcraft/src/control_server.rs`) unchanged. Upstream's
Windows crash filter and resize border, macOS Finder events, Space Mouse and safe-mode counter
are left out for the beta.
