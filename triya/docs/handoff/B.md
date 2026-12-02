# Handoff: Phase B (equipment model 1.0)

Plan: `triya/PLAN-2.md` §10 B. Thread "Build Triya 2.0 phase B", 2 Dec 2026. Decisions and numbers
are also in `triya/PROGRESS.md` (Decisions, Measurements) and ADR-0005 amendment 1.

## What was done
- **B.1 model 1.0** (`triya-vessel/src/model.rs`, `docs/vessel-schema.md` §0). `triya.vessel/1.0`
  adds `mark` on elements and attachments (unique within each list; `VesselDoc::mark_of` gives the
  mark or the id), `units {display: mm | inch}` (display only), `template {id, version}` and an
  `exchanger` block (`designation` plus free fields, ≤ 512 KiB, empty until Phase E). 0.1 documents
  upgrade on read (`VesselDoc::from_value_migrating`; only the tag changes); other
  `triya.vessel/*` tags are refused as "made by a newer Triya". `vessel-schema.json` regenerated.
  Four templates in `triya-vessel/templates/`.
- **B.2 storage** (`src/storage.rs`, ADR-0005 amendment 1). New vessels: plugin data
  (`triya/model.json`, `triya/regen.json`, `triya/meta.json`) plus the metadata marker
  `{schema, store: "plugin_data", model}`. Fallback: the beta's metadata layout (doc or chunks),
  chosen with `vessel.storage {to: "metadata"}` for plain-JSON saves (upstream refuses plugin data
  there). Beta designs open as they are and move to plugin data on the next store.
  `vessel.inspect` reports `storage {store, legacy, migrated_from, schema}` and `parts`.
- **B.3 `triya-shapes`** (new crate, layer 1, no dependencies; seam row 10 updated): ray picks on
  the revolved profiles (lines, arcs, quarter ellipses) giving element, axial position, azimuth,
  radius, point and normal; convex solids (sphere, cylinder, oriented box) with GJK distances;
  envelopes and `pairs_within`; ring sectors; girth seams. `triya-vessel/src/shapes.rs` turns a
  resolved vessel into these (profiles, seams, envelopes of nozzles, rings, horizontal saddles).
- **B.4 incremental regeneration** (`src/regen.rs`, `commands.rs::regenerate_inner`). Parts
  (elements, nozzles, supports) with fingerprints; join rules (a rebuilt or removed joined nozzle
  takes its host; a rebuilt host takes its nozzles); `full: true`; reply lists `rebuilt`, `kept`,
  `removed`; per-thread cancel (`regen::cancel::request(thread_id)`) checked between parts; the
  progress counters as before. Running it in the web compute worker is **Phase C's** (see
  Decisions).
- **B.5 commands** (`src/place.rs`, schemas in `src/schema.rs`): `vessel.place`, `move`, `copy`,
  `pattern`, `mirror`, `renumber`, `template.new`, `template.list`, `check`, `storage`, all with
  typed contracts and on the VESSEL tab (CREATE / INSERT / MODIFY / INSPECT).
- **B.6 tests**: `src/tests.rs` hostile test extended with five broken plugin-data states, plus
  `editing_commands_never_panic_on_hostile_params`; `tests/fuzz.rs` (10,000 cases, 0 panics);
  `tests/model_1_0.rs`; `tests/incremental.rs` (small vessel in the crates job; vessel A exit in
  the "Phase 3 exit" CI job as a second step).
- Fix found on the way: the nozzle placement check now allows one wall thickness past either end
  of the host (a nozzle at a bottom head's apex was refused).
- The upstream-gates workspace clippy (16 GB swap, `-j 3`) passes on main (run 46838871025).

## Numbers (4 vCPU container, test profile)
| what | value |
|---|---|
| vessel A, nothing changed | 0.01 s |
| vessel A, N1 moved, joined nozzles | 6.7–7.4 s (rebuilds E2, N1, N4); full 15–17 s |
| vessel A, N1 moved, separate nozzles | 0.96 s (rebuilds N1); full 7.9 s |
| fuzz, 10,000 cases | 0 panics, 49 s |

## Open items for the next phases
- **C (workspace UX):** run `vessel.regenerate` in the web compute worker (cancel and progress are
  ready); word upstream's "plugin triya not installed" storage message; offer
  `vessel.storage {to: "metadata"}` when a plain-JSON save is refused; panel UI for place by
  click (`vessel.place {ray}` takes the camera ray), move/copy/pattern/mirror/renumber, the
  `vessel.check` report and marks; show `migrated_from` once.
- **D1:** the joined-nozzle rebuild (two booleans with volume checks) is what keeps a moved
  nozzle at ~7 s; the nozzle plan's truck-era workarounds are D1's anyway.
- **D2:** envelopes for legs, brackets, chairs, clips, lugs and coils (`vessel.check` lists them
  under `not_checked`), and vertical saddles if ever needed.
- **E:** fill the `exchanger` block; its size cap is 512 KiB (plugin data has room).
- Chrome timing of the incremental regeneration: measure once it runs in the worker (C).
