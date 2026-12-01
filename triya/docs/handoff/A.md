# Handoff: Phase A (Upgrade Triya to SolidCraft 0.53)

Plan: `triya/PLAN-2.md` §10 A. Thread "Phase A implementation", 1 Dec 2026. Decisions and numbers
are also in `triya/PROGRESS.md` (Decisions, Kernel cases, Measurements, Owner decisions).

## What was done
- **A.1 merge.** Tag v0.53.0 (`3e72c48`) merged with a merge commit (10 text conflicts). Seams
  1–22 re-placed; 16–19 rewritten for ui-kit's `AppBar { mark, name }`. New seams: row 23
  (`all_command_specs` returns the extension slot's gathered list, because 0.53 caches the registry
  in a `OnceLock`) and rows 24–26 (window title, startup splash and pop-out view windows name the
  product through `toolbar::app_name()` / `toolbar::brand_mark`). Whitelist and seam patches are
  against v0.53.0 (`bash triya/ci/check-patch-whitelist.sh v0.53.0`).
- **A.2 crates.** All Triya crates and apps build on 0.53: `accept_computed` returns `Result`,
  `Body::mesh(&MeshTolerance::chord)`, `solidcore_record::{Vec2, Vec3}`, `solidcraft_theme::Tokens`,
  `write_dxf_drawing_units` (R2000 DXF, mm), `Id::unique`. triya-cli calls `solidcraft_cli::run()`
  (no more `build.rs`) and relays stdio MCP through a child to rename `serverInfo`. The shells call
  0.53's start-up sequence (`kernel::start`, `i18n::install`, `install_tables`, `install_tabs`,
  `navigation_slots::install`). Web shell re-merged; upstream's compute worker and release
  channels copied; `tickets.rs` left out; usage statistics off.
- **A.3** `vessel.ga.generate` / `vessel.ga.export`; `drawing.generate_ga` is an alias until
  Phase H; the old `drawing.export` is upstream's now.
- **A.4** Clay on new installs (theme and day slot), fixed light; saved themes kept; the first
  frame paints Clay's tokens (`triya-ui/tests/first_start.rs`). The shells also switch off
  upstream's Donate/Discord title-bar pills.
- **A.5 kernel.** Every Triya test passes on solidcore. All four captured kernel cases are fixed
  and exact; true knuckle/crown arcs are back in `emit::draw`; a neck-to-shell fillet works
  (`tests/kernel-cases/nozzle-shell-fillet.json`, 3.4 s). Runner: `examples/kernel_case.rs`.
- **A.6 web.** Release build works (CI adds 16 GB swap: wasm-bindgen needs > 15 GB). Browser
  *Join nozzles* default is on.
- **A.7 CI.** `upstream-gates` runs mesh-decisions, app-geometry, skills, ui-text-ids; the round
  trip opens our designs in unmodified v0.53.0.
- **A.8 spikes.** T5: keep the VESSEL tab (a Vessel workspace needs a `ViewKind`, i.e. a format
  change, or ~20 seam lines). T2: `plugin_data` round-trips in `.sc` containers, but a plain-JSON
  save refuses a design with plugin data. F1: drawing commands exist and run except
  `drawing.dimension.chain`, `drawing.weld`, `drawing.parts_list` (planned in 0.53; tracked by
  `triya-drawing/tests/upstream_drawing.rs`).

## Numbers (4 vCPU container)
| what | v0.25.1 (truck) | v0.53.0 (solidcore) |
|---|---|---|
| vessel A shell, native release | 2.2 s | 0.62 s |
| vessel A, nozzles separate, native | 41.1 s | 7.0 s |
| vessel A, nozzles joined, native | 438.8 s (N1, N4 fell back) | 13.6 s (all six joined) |
| vessel B / C, native | — | 5.4 s / 4.3 s |
| vessel A in Chrome: shell / separate / joined | 6.3 s / 87.3 s / 24.4 min | 2.4 s / 12.2 s / 25.3 s |
| web wasm raw / gzip / brotli | 89.4 MB / 26.8 MiB / 16.7 MiB | 180.6 MiB / 62.8 MiB / 43.0 MiB |
| BOM B / C vs handbook | within 2 % | 2,783.0 vs 2,781.5 kg / 744.0 vs 743.8 kg |

## Open items
- **Brand licence (owner decided 1 Dec: replace the icons with our own).** Separate thread. Until it
  lands, `triya-pages.yml` and `triya-cloudflare.yml` are manual-only and there is no release tag.
  The same thread should handle the other SolidCraft chrome left in the Triya shells: Help menu and
  start-page Donate/Discord links, and *Report a bug*, which opens an issue on
  `tangency-labs/solidcraft`.
- **R2 (T10) wired, not yet deployed.** The wasm is 43 MiB even as brotli (Cloudflare's per-file
  limit is 25 MiB), so the Cloudflare workflow uploads `<name>.wasm.br` to the R2 bucket
  `triya-cad-3d-wasm` and the Worker (`triya/cloudflare`) serves it; checked with `wrangler dev`.
  The first deploy waits for the icon thread and the owner's Cloudflare secrets (the token now
  also needs R2 edit, `triya/docs/cloudflare.md`).
- Vessel B's 20 in manway on the head centre goes to a separate body: a planning limit in
  `nozzle.rs` ("the neck misses its host"), not the kernel. D1.
- The nozzle plan's truck-era workarounds (rod then bore, pad trim tube, no revolved-cavity trims)
  are exact and fast on solidcore; D1 decides whether to simplify them and whether to model weld
  fillets.

## Traps found in upstream 0.53
- The registry is cached once: register Triya's commands before the first lookup, or rely on
  seam 23.
- `SolveApp::logic` (not `ui`) applies preferences and the theme; a test that only calls `ui`
  sees the dark default.
- egui panics when a `FullOutput`'s `textures_delta` is dropped unapplied: `.clear()` it in tests.
- The DXF writer escapes `°` and `%` itself; don't pre-escape.
- `cargo xtask web-offline-test` always failed its overlapping-downloads step (`state.usable` was
  never returned; upstream runs it non-blocking, #14591): seam 27 adds it. Upstream's ratchet checks
  (layers, app-geometry, ui-text-ids, mesh-decisions) run after `triya/ci/use-upstream-base.sh`.
- The cold Triya test build takes ~35 min on 4 vCPU and fills ~50 GB (each test binary is ~1 GB):
  delete `target/debug/deps` executables before release or web builds. Desktop dev builds need
  `-j2` or rustc gets OOM-killed on `solidcraft-engine`.

## Next step
Phase B (equipment model 1.0) starts from this merge: the model goes into `plugin_data`
(`triya/model.json`) with a metadata marker, and designs save as `.sc` containers only (plain-JSON
saves refuse plugin data).
