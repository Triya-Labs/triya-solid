# ADR-0002 — Overlay architecture, merge-based upstream sync, freeze until beta

**Status:** accepted 2026-10-17

## Context
Upstream ships several releases a day. A fork that edits upstream files broadly becomes
un-mergeable within days. We must add large modules, a rebrand, our own CI, and still pull
upstream fixes and the eventual kernel swap.

## Decision
1. **Overlay**: all Triya code lives in `triya/crates/*` and `triya/apps/*`, added to the
   workspace as ordinary members. Upstream files are edited only at **whitelisted seams**
   (`triya/patches/PATCHES.md`), each marked `Modified by Triya CAD 3D` where the syntax allows.
   CI (`triya/ci/check-patch-whitelist.sh`) fails on any other upstream diff.
2. **Sync model**: a true GitHub fork; `git merge upstream/main` (never rebase `main`) with
   `rerere` + `zdiff3`; root files we own outright (`README.md`, `NOTICE`, `triya-*.yml`) use
   `merge=ours` via `.gitattributes`. A daily workflow (`upstream-sync.yml`) merges into
   `sync/upstream`, runs the full gates and opens a PR, or opens one labelled conflict issue.
3. **Freeze**: no upstream merge until the tag `triya-v0.1.0-beta` exists. The sync workflow is
   `workflow_dispatch`-only until the cron line is uncommented after the beta.
4. **Upstream-first for mechanisms**: brand constants, the command-registration slot, and (later)
   a metadata extension block are proposed upstream early; when accepted, the corresponding seams
   are deleted.

## Alternatives rejected
- Rebase/patch-stack (VSCodium, ungoogled-chromium style): re-applies patches on every bump —
  a daily chore at this velocity.
- Submodule/subtree of upstream inside a Triya workspace: Cargo forbids nested workspaces and we
  would have to replicate upstream's root `[patch.crates-io]` → `vendor/` entries.
- Cargo git-dependencies on upstream crates with `[patch]`: good end-state for untouched
  layers, but cannot inject UI/branding, still needs the vendor patches, and `cargo deny` denies
  git dependencies in this workspace.

## Consequences
- Branding is a copy of the web shell (`triya/apps/triya-web`), not edits to upstream's.
- Identifiers stay upstream's (ADR-0006) so merges never collide on format or command ids.
- The first post-beta merge (~hundreds of upstream commits) is a dedicated two-day task
  (`prompts/08-first-upstream-merge.md`); expect the toolbar and layers seams to move.

## Amendment 2026-10-25 — freeze lifted early
The owner (Shubham, 2026-10-25) asked to move the fork onto upstream v0.22.0 before the beta:
nothing had shipped, and v0.22 brings stability and performance work the beta should have. The
v0.22.0 tag was merged as one merge commit (rule 2 unchanged: merge, never rebase `main`). Rule 3
now reads: upstream releases are merged by tag on the owner's request until `triya-v0.1.0-beta`;
the daily cron stays off until then. The base for the seam whitelist, the patches and the
roundtrip job is v0.22.0. Designs saved from now on are `solidcraft/35` and do not open in
SolidCraft releases older than v0.22.0 (ADR-0006's target is the current base).

## Amendment 2026-10-28 — v0.25.1
The owner (Shubham, 2026-10-28) asked to move onto upstream v0.25.1 (`37a586d`, 571 commits
after v0.22.0) before the beta, for its stability and performance work. Same procedure: one
merge commit of the tag, never a rebase. The base for the seam whitelist, the patches and the
roundtrip job is now v0.25.1. Designs saved from now on are `solidcraft/41` and open in SolidCraft
v0.25.1 and later.

## Amendment 3, 2026-12-01 — v0.53.0 (Triya 2.0 plan, phase A)
The owner (Shubham, 2026-12-01) approved the Triya 2.0 plan (`triya/PLAN-2.md`), whose first
phase moves the fork onto upstream v0.53.0 (`3e72c48`, 19,093 commits after v0.25.1): the solidcore
kernel replaces truck, and upstream gains a Drawing workspace the GA will be built on. Same
procedure: one merge commit of the tag, never a rebase. The base for the seam whitelist, the
patches and the roundtrip job is now v0.53.0. Designs saved from now on are `solidcraft/76` and
open in SolidCraft v0.53.0 and later.

Two things changed in what an upgrade must check:
- Upstream caches its command registry once (`all_command_specs`, a `OnceLock`). The extension
  slot keeps its own gathered list (seam row 23), so registering after the first lookup still works.
- Since Nov 2026 SolidCraft's branding and interface icon artwork are under the SolidCraft Brand
  Licence (`LICENSE-BRAND`), not MIT OR Apache-2.0. Building and testing the fork is allowed;
  distributing Triya with those icons needs the maintainers' written permission. The owner chose
  (2026-12-01) to replace them with Triya's own icons; the Pages and Cloudflare deploys stay
  manual-only until that replacement lands (PROGRESS.md "Owner decisions").
  Every upgrade now checks `LICENSE-BRAND` and ATTRIBUTION.md for newly brand-licensed files.

## Amendment 4, 2026-12-05 — v0.55.0 (beta base)
The owner (Shubham, 2026-12-05) asked to move the fork onto upstream v0.55.0 (`021f715`, 11,788
commits after v0.53.0: speed work, fillet improvements, per-design "Certify geometry") as the base
for the beta. Same procedure: one merge commit of the tag. Because upstream tags releases on a
release branch, git sees two merge bases; the merge is built with `git merge-tree
--merge-base=v0.53.0` and `git commit-tree` (`docs/sync-playbook.md` §1a), which yields the same
two-parent merge commit. The base for the seam whitelist, the patches and the round-trip job is
now v0.55.0. Designs saved from now on are `solidcraft/78` and open in SolidCraft v0.55.0 and
later. No new file came under `LICENSE-BRAND`; four new icon ids got Triya's own masters.

## Amendment 5, 2026-12-22 — v0.69.1 (beta base)
The owner (Shubham, 2026-12-22) asked for one last base move before the beta on 1 January 2027: onto
upstream v0.69.1 (`a8f497e`, 23,864 commits after v0.55.0), for its speed work and its weld and
fillet improvements. Same procedure as amendment 4, with v0.55.0 as the merge base. The base for the
seam whitelist, the patches and the round-trip job is now v0.69.1. Designs saved from now on are
`solidcraft/98` and open in SolidCraft v0.69.1 and later. No further base move before the beta, unless
an upstream release fixes a crash or data loss we can reproduce.

New in what an upgrade must check: upstream's new workflow files are left out of the repository
(`patches/PATCHES.md` "Left out"), because a workflow on main runs, and the nightly ones bill the
owner's Blacksmith account.

## Amendment 6, 2026-12-31 — v0.78.0 (base of 0.4.0-beta)
The owner (Shubham, 2026-12-31), with 0.3.0-beta live and tagged, asked for the next release on
upstream's current version: v0.78.0 (`318a441`, 23,341 commits after v0.69.1). Same procedure as
amendment 5, with v0.69.1 as the merge base. The base for the seam whitelist, the patches and the
round-trip job is now v0.78.0. Designs saved from now on are `solidcraft/108` and open in SolidCraft
v0.78.0 and later; designs saved by 0.3.0-beta open unchanged (`plugin_data.rs`, a design saved by the
live version). Two seams went (rows 36 and 47: upstream now does what they did), one came (row 52).
