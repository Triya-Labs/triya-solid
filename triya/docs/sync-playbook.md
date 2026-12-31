# Upstream sync playbook

Policy: ADR-0002. Base: v0.78.0 since 2026-12-31 (v0.69.1, v0.55.0, v0.53.0, v0.25.1, v0.22.0 before it). Releases are merged by tag on request until `triya-v0.1.0-beta`; then daily.

## 1. Manual merge (what the bot does, by hand)
```bash
git fetch upstream --tags
git checkout -b sync/upstream main
git merge --no-ff upstream/main          # zdiff3 markers; rerere replays known resolutions
# conflicts? see §2
bash triya/ci/check-patch-whitelist.sh upstream/main
export CARGO_TARGET_DIR="$PWD/target"; cargo xtask ci
cargo test -p triya-stdlib -p triya-vessel -p triya-drawing -p triya-ui
cd triya/apps/triya-web && trunk build --release && cd -
git push -u origin sync/upstream && gh pr create --fill --label upstream-sync
```
Record in `PROGRESS.md` Log: upstream range merged, seams re-placed, anything that moved.

## 1a. Merging a release tag from upstream's release branch (v0.55.0 and later)
Upstream tags releases on a release branch, so `git merge-base --all main <tag>` can return two
bases (v0.55.0: v0.53.0 and `37a586d`) and `git merge <tag>` then reports hundreds of false
conflicts. Merge against the previous tag instead and record both parents:
```bash
git merge-tree --write-tree --merge-base=v0.53.0 main v0.55.0   # tree id + the real conflicts
git checkout -B <branch> main && git read-tree -u --reset <tree>  # conflict markers in the files
# resolve, git add -A, then:
git commit-tree "$(git write-tree)" -p main -p v0.55.0 -m "Merge SolidCraft v0.55.0" | xargs git reset --soft
```
v0.69.1 (2026-12-22) went the same way with `--merge-base=v0.55.0`: 7 text conflicts; v0.78.0
(2026-12-31) with `--merge-base=v0.69.1`: 7 as well. In a fresh cloud clone fetch the two tags alone
for the trial (`git fetch --no-tags --depth 1 upstream refs/tags/<tag>:refs/tags/<tag>`) and the
history between them (`--shallow-exclude=<old tag>` or no depth) before the push: GitHub refuses a
merge commit whose parent's history is missing.

**Drop the workflows upstream added** before the first push (`git diff --diff-filter=A --name-only
<old tag> <new tag> -- .github/workflows`): a workflow file on main is an enabled workflow, and
upstream's nightly ones bill paid runners. List them under "Left out" in `patches/PATCHES.md`;
`check-patch-whitelist.sh` keeps them out.
Then `cargo update -w`, `bash triya/ci/refresh-seam-patches.sh <tag>`, bump the tag in
`triya-ci.yml` and the `triya/ci/*.sh` defaults, and add recipes for new icon ids (below).

## 2. Resolving conflicts (agent recipe)
Conflicts can only occur in: (a) seam files (`Cargo.toml`, `engine/cmd/mod.rs`,
`ui-egui/toolbar.rs`, `ui-egui/workspace.rs`, `home.rs`, `help.rs`, the three locale JSONs, `xtask/layers.rs`, `xtask/web_offline.rs`),
(b) `Cargo.lock`, (c) root files with `merge=ours` (should not conflict), (d) a Triya crate that
depends on an upstream API that changed (compile error, not a git conflict).

- **Seam file**: take **theirs**, then re-insert our marked one-liner at the new anchor:
  `git checkout --theirs <file>` → edit → `git add <file>`. `triya_extra.rs` is a new file and
  never conflicts; its two call sites in `mod.rs` do. Update the anchor column in `PATCHES.md`
  and regenerate `0001-seams.patch` (`git diff upstream/main -- <seam files> > triya/patches/0001-seams.patch`).
- **Locale JSON**: take theirs, re-add the `ui.heading_vessel` line (keep catalogs sorted —
  `cargo xtask lists --fix`).
- **`Cargo.lock`**: `git checkout --theirs Cargo.lock && cargo update -w --offline || cargo generate-lockfile`; verify the triya crates are still in it.
- **API change breaking a Triya crate**: fix in `triya/`; if upstream renamed a command id or
  param our generator uses, update `triya-vessel::emit` and the `docs/upstream-map.md` table in
  the same PR. `cargo semver-checks --baseline-rev <last-merged-sha> -p solidcraft-engine` gives
  an early list (misses type/generic changes).
- **New or changed upstream icons**: upstream's masters are brand-licensed (LICENSE-BRAND); Triya
  builds draw `triya/icons/svg`. `python3 triya/icons/tools/build_icons.py` fails and names every
  icon id upstream added without a Triya recipe: add one in `triya/icons/tools/recipes.py` (or a
  drawing in `originals.py`), regenerate, and run `python3 triya/ci/check-brand-assets.py source`.
  An upstream master newly marked MIT OR Apache-2.0 may be copied (`U()`); never one whose row
  names LICENSE-BRAND. If upstream moves `let svg_dir` in `crates/look/build.rs`, re-place seam 28.
- **Format bump upstream**: nothing to do — we store nothing in the format (ADR-0005), but run the
  metadata round-trip test and open a pre-merge design to confirm the vessel JSON survived.
- Finish: `git commit` (rerere records the resolution; the bot commits `triya/rr-cache`).

## 3. The first upstream merge (done 2026-10-25: v0.14.0 → v0.22.0, one merge)
Done in one merge of the `v0.22.0` tag (9 text conflicts, all expected). What moved: seams 6/15
to `ui-egui/src/workspace.rs` (ribbon redesign), seams 16-19 to new lines, `triya-ui` onto
`ui_kit`, the web shell three-way merged (base = upstream v0.14 web shell). The recipe below is
kept for the next large jump.

Expect several hundred upstream commits (format 25 → N, ribbon redesign, kernel FFI work).
1. Read upstream `CHANGELOG`/release notes for v0.15–v0.x: list renamed commands, moved files,
   changed `CommandSpec` fields.
2. Merge **tag by tag** (`v0.15.0`, `v0.16.0`, …) rather than straight to `main` — smaller
   conflict sets, rerere learns each seam move once.
3. After each tag: whitelist check, `cargo xtask ci`, regenerate reference vessels A/B/C, compare
   volumes and the three golden sheets; capture any kernel regression in `kernel-cases/`.
4. When done: arm the cron in `upstream-sync.yml`, post the two upstream issues if not yet done.

## 4. Upstream-first loop for a mechanism we need
1. Implement in `triya/` behind the smallest seam.
2. Open an upstream issue (owner posts) describing the hook; if welcomed, open a PR to upstream
   from a branch cut from `upstream/main` (not from our `main`), following upstream's claim rules.
3. When merged upstream and pulled in, delete the seam row and the marker.

## 5. Copied upstream files (re-merge on every sync)
`triya/apps/triya-web/{index.html, sw.js, Cargo.toml, Trunk.toml, src/*.rs}` are copies of
`apps/solidcraft-web`. Three-way merge them with the previous upstream copy as base:
`git show <old>:apps/solidcraft-web/<f> > base; git show <new>:apps/solidcraft-web/<f> > theirs;
git merge-file triya/apps/triya-web/<f> base theirs`, then fix brand strings and bump the
"Copied from SolidCraft vX" headers. New upstream files are copied with an SPDX header and a
"Copied from SolidCraft vX" line, with `solidcraft_web`/`solidcraft-web` names changed to
`triya_web`/`triya-web` (v0.53.0: `build.rs`, `compute-worker.js`, `channel-storage.txt`,
`src/{channel,compute_protocol,compute_worker,form_check_worker,keep,mouse_buttons,usage,wheel_samples}.rs`).
Files Triya leaves out on purpose: `src/tickets.rs` (SolidCraft's support service).
v0.69.1 added `src/{ahead_worker,mesh_loader,mesh_wire,pen_detection}.rs`,
`src/pen_detection/browser.rs` and a build script that stamps the commit: `build_stamp.rs` is a copy
of `apps/solidcraft-cli/build_stamp.rs` whose repository root is three folders up.
The loading screen is Triya's own since Dec 2026 (UX item U2): the elements in `index.html`, the
script that counts the download, and `loading.css`, a copy of `assets/styles/web/loading.css` in the
Clay themes' colours. Merge upstream's changes to both by hand and keep the ids `solidcraft_loading`,
`solidcraft_progress` and `solidcraft_progress_text` (`src/main.rs` and `xtask web-offline-test` look
the first one up). Upstream's logo file is under `LICENSE-BRAND`: never link it.
v0.78.0 added `src/unnamed_keys.rs`, the message kinds 12 and 13 of `compute_protocol.rs` (Triya's own
moved to 14 to 17: they always go after upstream's last), a `sw.js` that keeps the WebAssembly in
16 MB parts, a download that tries again by itself, and `build.rs` stamping
`SOLIDCRAFT_EVALUATION_SOURCE` (seam 52).

v0.25.1 → v0.53.0 (2026-12-01) was one merge of the tag, not tag by tag: ~19,100 commits but
only 10 text conflicts, because the overlay touches so few upstream lines.

After an upstream merge, bump the tag in `.github/workflows/triya-ci.yml` everywhere it is named:
`check-patch-whitelist.sh`, `refresh-seam-patches.sh --check` and `use-upstream-base.sh`.
The last one points `origin/main` at the upstream tag so that upstream's ratchet checks (layers,
app-geometry, ui-text-ids, mesh-decisions) judge only what Triya adds; their own bases (the merge
base with our `origin/main`, `HEAD~1`, or upstream's `xtask/kernel-coupling.txt`, which v0.53.0's
own code already exceeds by 3 paths) count upstream's changes as Triya's.
