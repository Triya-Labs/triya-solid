# Upstream proposals (drafts for the owner to post)

Issue texts for `tangency-labs/solidcraft` (REPO-SETUP.md §9, PLAN T1.5). The agent drafts them
and the owner posts them (AGENTS.md §4: nothing is posted upstream in the owner's name by an
agent). Each one, if accepted, removes seams or workarounds listed in `triya/patches/PATCHES.md`.
Line numbers refer to v0.14.0 (`2bb9c81`).

Fill in before posting: nothing. The fork's link is `https://github.com/Triya-Labs/triya-solid`.
After posting, add the issue URL to the table and to PROGRESS.md "Log".

| # | title | removes | posted |
|---|---|---|---|
| 1 | Registration point for out-of-tree command arrays | seams 3–5 (`cmd/mod.rs` lines, `triya_extra.rs`) | — |
| 2 | Centralise brand constants | `triya-cli` MCP output rewrite, the About takeover, upstream names left in Triya's menus | — |
| 3 | `space_mouse` test fails when `SolveApp::new` is slow | the occasional re-run of upstream CI on fork PRs | — |
| 4 | Let an app add toolbar tabs at runtime | seams 6–9 (`TABS += "VESSEL"`, three catalog lines) | — |

---

## 1. Registration point for out-of-tree command arrays

**Title:** Registration point for out-of-tree command arrays

Hi! I maintain Triya Solid (https://github.com/Triya-Labs/triya-solid), a downstream fork that
adds a parametric pressure-vessel module on top of SolidCraft v0.14.0. It is based on SolidCraft
and not affiliated with the project.

The module is a set of `CommandSpec`s (`vessel.new`, `vessel.set`, `vessel.regenerate`, …) that
build geometry only by running SolidCraft's own commands. Today there is no way for a crate outside
`crates/engine` to add specs to the registry: `command_specs()` (`crates/engine/src/cmd/mod.rs`)
concatenates the engine's static per-module arrays, and `find_command`/`Session::execute` go
through it. The module's crate depends on `solidcraft-engine` (it needs `Session`, `CommandSpec`
and `params`), so the engine cannot list it either without a dependency cycle.

What we do in the fork: a new file `crates/engine/src/cmd/triya_extra.rs` with
`register(&'static [CommandSpec]) -> Result<(), String>` (idempotent for the same slice, refuses an
id already registered, case-insensitively) and `extend(&mut Vec<CommandSpec>)`, called at the end
of `command_specs()`. The app shells call `register` once before the first `Session`. A poisoned
lock reads as "nothing registered", never a panic.

Proposal: the same thing upstream under a neutral name (e.g. `cmd::extra::register`), or any
mechanism you prefer. It looks like the smallest useful step toward plugins (#1221): out-of-tree
commands get the toolbar, palette, scripts, CLI, control channel and MCP for free, because they all
read the registry. We'd be glad to send the PR, with tests: duplicate ids are refused, register is
idempotent, and a registered command runs through `Session::execute` as one undo step.

One thing to decide: upstream's `hostile_params_never_panic` and the registry tests can't see
runtime-registered commands, so a downstream crate has to carry its own sibling tests. We do that,
and a public test helper that runs the hostile-params sweep over a given slice would make it easier.

---

## 2. Centralise brand constants

**Title:** Centralise brand constants (product name, app id, URLs, About text)

Hi! Triya Solid (https://github.com/Triya-Labs/triya-solid) is a downstream fork of SolidCraft
v0.14.0. It is based on SolidCraft and not affiliated with the project. We rename only what users
see and keep every identifier (`.solidcraft`, `solidcraft/N`, command ids, `SOLIDCRAFT_*`), so
designs open in both.

The user-facing name is spread over many literals, so a downstream build can't change it without
editing upstream files. Examples in v0.14.0:

- `crates/mcp/src/server.rs:145`: `serverInfo: {"name": "solidcraft", "title": "SolidCraft"}`,
  with no parameter on `Server::new`;
- `crates/ui-egui/src/help.rs`: `"About SolidCraft"` (menu item and window title), the About body,
  `DOCS_URL`, and the first line of `diagnostics()`;
- the update checker's release repository, window titles, and status messages that name the app.

What we do in the fork instead of editing them: `triya-cli` passes the MCP server a writer that
rewrites `serverInfo` in the `initialize` answer, and the Triya shells take over `app.help.about`
to show their own window. Menu labels such as "About SolidCraft" still show the upstream name.

Proposal: one module (e.g. `solidcraft_engine::brand` or a small `solidcraft-brand` crate at L0)
holding `APP_NAME`, `APP_ID`, `DOCS_URL`, `RELEASES_REPO` and `about_text()`, with defaults equal to
today's values. Downstream builds could then override it in one place: a `Brand` value passed to
`SolveApp::new` / `Server::new`, or a one-file patch. `docs/compatibility.md` already lists the
renames this project went through (SolveCraft → SolidCraft), so this would also make any future
rename a one-file change. Happy to send the PR.

---

## 3. `space_mouse` test fails when `SolveApp::new` is slow

**Title:** `each_frame_hands_the_view_its_motion_through_the_drivers_mapping` depends on startup time

`apps/solidcraft/src/space_mouse.rs`, test
`each_frame_hands_the_view_its_motion_through_the_drivers_mapping` (around line 487) builds the
`Reading` with `now = Instant::now()` and only then calls `SolveApp::new(...)`, which takes about
0.5 s on a loaded CI runner. `Reading` values count as stale after `STALE_AFTER` = 150 ms (line 21),
so by the time `mouse.tick` runs, the rotation reads as `[0; 3]` and
`app.viewport.device_motion` is `None`. The test then panics at
`expect("the frame hands the page its motion")`.

We saw it fail on a fork's main branch and in a local run, and pass on a rerun. It only fails when
`SolveApp::new` is slow.

Fix: build the app first, then take `now` and the reading:

```rust
let mut app = SolveApp::new(solidcraft_engine::Session::default(), solidcraft_ui_egui::Services::default());
app.home.open = false;
let now = Instant::now();
let mut reading = Reading::new(now);
// … rest unchanged
```

(Context: Triya Solid, https://github.com/Triya-Labs/triya-solid, a downstream fork based on
SolidCraft v0.14.0, not affiliated with the project. We run your CI on our PRs.)

---

## 4. Let an app add toolbar tabs at runtime

**Title:** Let an app add toolbar tabs at runtime

Panel contents already come from `CommandSpec.tab`/`.panel` (`toolbar_custom::panel_lists`), but
the tab row is the fixed constant `crates/ui-egui/src/toolbar.rs` `TABS`, and the i18n tests require
every tab in each complete catalog. To show our `VESSEL` tab we add it to `TABS` and add one line to
`assets/locales/{en,ja,zh}.json`.

Proposal: tabs = `TABS` plus any `CommandSpec.tab` that isn't in it (ordered after the built-in
tabs), with the label taken from the catalog when present and from the tab id otherwise. The i18n
test would then cover only the built-in tabs. This depends on #1 (out-of-tree commands); post it
after #1 is accepted, or fold it into that issue.

(Context as above: Triya Solid, https://github.com/Triya-Labs/triya-solid, based on SolidCraft,
not affiliated.)

---

## 5. Hand an evaluated model back from the compute worker

**Not to be posted: v0.69.1 has what it asks for.** A design container with its saved model
(`io::write_design_container_with_cache`) carries an evaluated design between two instances of the
app, `Model::adopt_whole` reads it back without evaluating, and `Model::prime` lets the page's own run
of the command take the results. `triya-vessel/src/ahead.rs` is built on these.

**Title:** Let a web app run a long command in the compute worker and take its evaluated result back

In the browser, `vessel.regenerate` (our command that builds a pressure vessel from many features
inside one undo step) takes seconds on the window thread. On the desktop we run it on a scratch
session (`Session::scratch`) on another thread and install the result with
`Session::accept_computed`, so the window stays live. The web shell's compute worker can run
commands, but there is no public way to send the evaluated state (`EvalCache`, bodies, the
undo step) from the worker's session back to the page's: the worker can only return JSON. So a
web app either blocks the window or re-evaluates the whole design on the page after the worker
finishes, which costs the same time.

Proposal: a serialisable "computed result" (the document plus the evaluated bodies, as
`accept_computed` already takes from a scratch session) that the worker protocol can return and
the page can install, or a `compute_worker::run_command(id, params) -> Future<Result<…>>` that
does both ends. We would use it for any long command registered from outside the crate.

(Context: Triya Solid, https://github.com/Triya-Labs/triya-solid, a downstream fork based on
SolidCraft v0.53.0, not affiliated with the project.)

---

## 6. A hook for a workspace drawn by the app

**Title:** Let an app add a workspace (dock layout and a viewport overlay) without a new `ViewKind`

Our VESSEL tab draws a component tree, an inspector and an elevation strip as docked areas around
the 3D view, after `SolveApp::ui`. To stay out of the way we read `app.viewport.rect`, guess the
ribbon card's height (`toolbar::ribbon_height` is crate-private) and check
`ctx.layer_id_at(pos)` to see whether a click reached the bare view (`viewport.layer` is
crate-private). Upstream's own browser and view cube keep their places, so the docks are fitted
around them by fixed offsets.

Proposal: a small public surface: `toolbar::ribbon_height(app)`, `viewport::is_bare_view(app, pos)`
and a per-tab flag to hide the model browser while a tab is active (or a `Workspace` trait an
app can register for a tab, drawing into the same docks upstream's workspaces use).

(Context as above.)

---

## 7. Keep a body's display plan and mesh when an equal body replaces it

**Title:** Let an evaluated body take the display plan and mesh of an equal body it replaces

Our web app evaluates a design in a worker, reads the finished model back with `Model::adopt_whole`
and takes its results through `Model::prime`. After a change to one part of a 417-body design, every
body after the changed feature comes from the worker's copy: equal in content to the body on screen,
but with empty display cells, so all of their plans and meshes are made again (5.4 s natively for a
change that took 2.9 s to evaluate, more in a browser). `ModelBody`'s cells are private, so an app
cannot hand them over.

Proposal: a method such as `Model::take_displays(&mut self, from: &Model)` that gives each body
without a plan or mesh those of the body with the same feature, name and `Body::same_content` in
`from` (`Model::prime` could do it by itself).

(Context: Triya Solid, https://github.com/Triya-Labs/triya-solid, a downstream fork based on
SolidCraft v0.78.0, not affiliated with the project.)
