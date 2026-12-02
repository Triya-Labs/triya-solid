# ADR-0005 — Where the vessel document lives inside a `.solidcraft` design

**Status:** accepted 2026-10-18 (confirmed against `crates/doc/src/metadata.rs`; implemented and round-trip-tested in the skeleton)

## Context
`vessel.regenerate` needs the `triya.vessel/0.1` JSON back when a design is reopened. Triya must
not add a `FeatureKind` or a format `pending/` file (ADR-0002/0003): a fork pending file would
write `solidcraft/26` and collide with upstream's next format. The file must still open in
unmodified upstream.

## Decision
Store the vessel record in **`Document.metadata`** under the reverse-DNS key
`in.openengtools.triya.vessel` — upstream's sanctioned slot for other tools' data (set via the
`document.metadata.set` command; saved with the design, undoable, round-trips unvalidated). The
record is `{schema, doc, generated: {features}}`. Limits upstream enforces: ≤ 64 KiB per value,
≤ 256 KiB total → serialise compactly (skip defaults); above 60 KiB split into
`in.openengtools.triya.vessel.<n>` chunks (≤ 3) with a `….chunks` count (T2.5). The GA sheet
definition uses `in.openengtools.triya.sheet`.

## Options considered
1. `Document.metadata` — chosen.
2. A string user parameter `TRIYA_VESSEL_JSON` — fallback only if metadata disappears upstream.
3. Side-car file (OPFS/next to the design) — survives upstream but not file sharing; no.
4. Group-header feature carrying the JSON in its notes — depends on folder notes persisting; no.

## Consequences
- The vessel JSON must stay small and stable: `schema` field with semver; unknown fields
  preserved on read (`#[serde(flatten)]`), so older Triya opens newer files.
- A design may contain **one** vessel in the beta (multi-vessel post-beta: key per vessel id).
- If upstream adds a proper extension block (we propose it), migrate with a one-shot
  `vessel.migrate_storage` command.

## Amendment 1 (2026-12-02, Plan-2 B.2): plugin data first, metadata as the fallback
Upstream v0.53.0 added `Document.plugin_data` (`crates/doc/src/plugin_data.rs`): files a plugin
keeps beside the design, stored byte for byte under `plugins/` in a `.sc` container, with no size
cap of the metadata kind. The A.8 spike (`triya-vessel/tests/plugin_data.rs`) showed that
unmodified upstream keeps them through open and save. The 1.0 model and an exchanger's will
outgrow the 240 KiB the metadata chunks can hold, so:

- **New vessels live in plugin data.** Files: `triya/model.json` (the `triya.vessel/1.0`
  document), `triya/regen.json` (what the last regeneration built: features, folder and one
  record per part with its fingerprint, for incremental regeneration, B.4) and
  `triya/meta.json` (upstream's plugin record: plugin, name, version, format).
- **The metadata key stays, as a marker**: `{"schema", "store": "plugin_data", "model":
  "triya/model.json"}` (small, so "does this design have a vessel?" is one metadata lookup and
  upstream tools see that Triya data is there).
- **The metadata layout is the fallback**: `{"schema", "store": "metadata", "doc" | "chunks",
  "generated"}`, as in the beta. Upstream refuses a plain-JSON save of a design with plugin data,
  so `vessel.storage {to: "metadata"}` moves the vessel there before such a save, and
  `{to: "plugin_data"}` moves it back. The UI (Phase C) offers it when a plain-JSON save is
  refused.
- **Beta designs** (a metadata record without `store`) open as they are; the `triya.vessel/0.1`
  document is upgraded in memory, and the first command that stores the vessel moves it to
  plugin data. A design is never rewritten just by opening it.
- Upstream's storage report lists the plugin `triya` as not installed (it is a native overlay,
  not a loaded plugin); the files are still kept. Phase C words the message.
- The planned `vessel.migrate_storage` command is `vessel.storage`.
