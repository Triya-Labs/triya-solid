<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# ADR-0008 — The product is called Triya Solid

**Status:** accepted 2026-12-05 (owner, plan "Triya Solid beta: final changes", workstream 3)

## Decision
The display name changes from "Triya CAD 3D" to **Triya Solid** everywhere people see it: window
title, app bar, About, start page, PWA manifest (`name` and `short_name`), web page titles and og
tags, the landing page, MCP `serverInfo.name = "triya-solid"` (title "Triya Solid"), the
Cloudflare Worker `triya-solid` and its R2 bucket `triya-solid-wasm`, workflow names, README,
NOTICE and the living docs. The seam marker becomes `Modified by Triya Solid: <why>` and the
file header `Copyright (c) 2026 Triya Solid contributors`.

The source moves to **github.com/Triya-Labs/triya-solid** and the site to
**https://triya-solid.openengtools.com/** (Cloudflare custom domain, landing page at `/`, the app
at `/app/`); `triya-brand::HOMEPAGE` and `REPO` say so.

**Kept on purpose**: the app id `in.openengtools.triya` (also the PWA `id`, so an installed web
app updates in place), the binaries `triya` and `triya-cli`, the `triya-*` crate names, the
`vessel.*` / `hx.*` command ids, the metadata key `in.openengtools.triya.vessel` and the plugin id,
the `.sc` extension and the `solidcraft/N` format tag. Everything in ADR-0006 other than the name
and the addresses still holds.

**Dated history keeps the old name**: `triya/PROGRESS.md`, the ADRs, `triya/docs/handoff/`, the
0.1/0.2 release notes, `triya/SKELETON-REPORT.md` and the early phase prompts say what was true
when they were written.

## How
`triya/ci/rename-triya-solid.sh` does the mechanical part (one ordered set of substitutions over
every text file outside dated history, then refreshes the seam patches) and is idempotent, so it
runs again after an upstream merge; `--check` fails when an old name is left. A line holding
`triya-rename: keep` is skipped: `triya_brand::LEGACY_APP_NAMES` lists "Triya CAD 3D" so that
an older desktop install keeps its settings folder and a design saved before the rename still has
its vessel recognised in upstream's plugin-data notice.

## Consequences
- Saved designs, preferences, MCP client configs that start `triya-cli mcp`, and installed PWAs
  keep working; only an MCP client that matches the server *name* sees the new one.
- Screenshots taken before the rename show the old name; README images are re-taken.
