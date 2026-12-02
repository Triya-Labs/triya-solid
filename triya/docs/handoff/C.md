# Handoff: Phase C (Vessel workspace)

Plan: `triya/PLAN-2.md` §10 C. Thread "Build Triya 2.0 phase C workspace", 2 Dec 2026. Decisions
and numbers are also in `triya/PROGRESS.md` (Decisions, Measurements). Review gate: Shubham
reviews the workspace before the PR merges (screenshots and a recording in the project files,
`screenshots/phase-c/`).

## What was done
All of it is in `triya/crates/triya-ui/src/vessel/`; no new seams.
- **C.1 workspace frame** (`workspace.rs`, `tree.rs`, `inspector.rs`, `units.rs`). While the
  `VESSEL` tab is active the workspace draws docked panels around the 3D view (the A.8 decision:
  the tab and docks, not a native workspace): the component tree (elements bottom to top, their
  attachments under them, a context menu with copy, pattern ×2/×4/×8, mirror, delete), the
  inspector (pages Element/Attachment, Checks, Schedule, Drawing, JSON, Tables; every value shows
  where it comes from: typed, inherited, preset, derived, table with its `verified` grade), the
  toolbar (Templates…, quick add, place tools, supports, units mm/in, auto regenerate, x-ray,
  marks, keys) and the elevation strip. `Alt+1/2/3` fold the tree, inspector and strip.
- **C.2 strip and wheel** (`strip.rs`, `wheel.rs`). The strip is the profile drawn to scale with
  seams, nozzles and supports at their elevations: drag a seam or a nozzle (10 mm steps, Shift
  50 mm), `+` inserts a course. The wheel shows every shell attachment at its azimuth:
  drag to turn (5°, Shift 22.5°), Ctrl copies; clashes are ringed.
- **C.3 place tool and handles** (`view3d.rs`). Place Nozzle/Manway/Saddle/Lug/Clip: a ghost
  follows the pointer on the analytic surface (`triya_shapes` ray picks, not meshes), click drops
  it through `vessel.place`; head nozzles are placed parallel to the axis at a snapped radius.
  The selected attachment has handles for elevation, azimuth, projection and tilt; Ctrl-drag
  copies; marks are labelled in the view; x-ray ghosts the shell.
- **C.4** templates gallery and wizard (`gallery.rs`, `vessel.template.new {replace: true}`),
  nozzle schedule grid with paste from a spreadsheet (`schedule.rs`: headers recognised by name,
  sizes like `6"`, `NPS 1 1/2`, `DN150`; rows update nozzles by mark or add new ones), live
  checks panel (`checks.rs`, `vessel.check` after each regenerate, clearance 25 mm and seam
  clearance 50 mm by default, rows select the attachment), keyboard map (`keys.rs`, `?`; keys
  upstream already binds are skipped and marked).
- **C.5** `tests/phase_c_exit.rs` (headless, in the crates CI job): vessel A from the first
  template in **23 actions**, checked against `vessel-a.json` (stations, head type, N1–N5 and M1
  positions within 25 mm and exact angles, sizes and classes, lugs, chairs, bodies).
  `triya/ci/c5-walkthrough.js` runs the same steps over the control channel against the desktop
  app or the web app (24 actions: the paste box's button is the extra one, since the control
  channel can't hand over a clipboard paste) and screenshots every action.
- Phase B items: regeneration runs off the window thread on the desktop (scratch session on a
  thread, cancel on change, folded into the edit's undo step); in the browser it runs on the
  window thread after a 1.2 s pause (see Decisions: upstream's compute worker can't hand an
  evaluated model back; upstream proposal 5). Upstream's "plugin triya not installed" notice is
  reworded; a refused plain-JSON save offers *Keep the vessel in metadata*
  (`vessel.storage {to: "metadata"}`); `migrated_from` is shown once.
- Fixes found by repeating the desktop walkthrough: a value typed in the inspector could be
  dropped. Fields now have stable ids; the focused field's text survives the reload a finished
  regeneration causes; a field that loses the keyboard unseen (in a frame it was not drawn)
  still commits; and the inspector is drawn before the tree and the view, so clicking another
  element commits the field first (`a_typed_value_is_kept_when_another_element_is_clicked`).
  The toolbar no longer wraps *Supports* one letter per line on narrow windows.

## How to run the walkthrough
- Desktop: `cargo build -p triya`, start `triya --control 7901` (Xvfb is fine; clear `~/.local/share/solidcraft/recovery` first
  after a killed run, or the recovery dialog covers the view), then
  `node triya/ci/c5-walkthrough.js desktop 7901 "$(cat ~/.local/share/solidcraft/control/7901.token)" <out>`.
- Web: `trunk build --release` in `triya/apps/triya-web`, serve `dist/triya-web`, then
  `node triya/ci/c5-walkthrough.js web http://127.0.0.1:<port>/ - <out>` (Playwright Chromium).
- The script checks the resulting stack, the six scheduled nozzles and the lugs against vessel
  A and exits 1 when they differ or above 25 actions; `result.json` holds the actions, the
  screenshots' labels, the regenerate times and `vessel.inspect`. Under a bare X server the
  window is never the active one: the script waits for `triya:typing:<key>` (the field has the
  widget focus) before it types.

## Open items for the next phases
- **F1:** the workspace's Drawing page still calls the GA commands as before; once F1's
  `triya-ga` lands, *Generate GA* should run `vessel.ga.generate` and then
  `workspace::enter(app, "drawing")` (agreed with the F1 thread; F1 edits `drawing.rs` itself).
- **D1/D2:** `vessel.check` lists legs, brackets, chairs, clips, lugs and coils under
  `not_checked` (the panel says so); the inspector's kind lists grow with D1's new kinds (use
  wildcard arms; D1 adds jacket and the ellipsoidal preset labels).
- **D2:** once `triya_vessel::edit::kind_label` exists on main, the component tree's wildcard
  arm in `tree.rs` (`a.kind.name().replace('_', " ")`) should call it so D2's new kinds read by name.
- **Browser regeneration in a worker** waits on upstream (proposal 5 in
  `triya/docs/upstream-proposals.md`); proposal 6 asks for a workspace hook so the docks could
  become a real workspace later.
- The walkthrough is not a CI job (it needs the desktop app or a release web build); the
  headless test is.
