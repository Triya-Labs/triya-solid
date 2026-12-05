#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
# Rename the product "Triya CAD 3D" to "Triya Solid" and the old repository and site addresses to
# Triya-Labs/triya-solid and triya-solid.openengtools.com (ADR-0008). Idempotent: run it again
# after an upstream merge and it only touches what the merge brought in with the old name.
#
# Kept on purpose (ADR-0008): the app id in.openengtools.triya, the binaries triya and triya-cli,
# the triya-* crate names, the vessel.* / hx.* command ids and the metadata key
# in.openengtools.triya.vessel. Dated history keeps the name it was written with (the paths in
# HISTORY below). A line containing the text `triya-rename: keep` is left alone (legacy names
# that must stay readable, such as triya_brand::LEGACY_APP_NAMES).
#
# Usage: triya/ci/rename-triya-solid.sh            rename, refresh the seam patches, report
#        triya/ci/rename-triya-solid.sh --check    fail if any old name is left outside history
set -euo pipefail

CHECK=0
if [ "${1:-}" = "--check" ]; then CHECK=1; fi
ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"

# Old names, most specific first (the perl below applies them in this order).
OLD='shubhs650|triya-cad-3d|Triya CAD'

# Dated history and generated files: never rewritten by this script.
HISTORY=(
  ':!triya/PROGRESS.md'
  ':!triya/SKELETON-REPORT.md'
  ':!triya/adr/*'
  ':!triya/docs/handoff/*'
  ':!triya/docs/releases/v0.1*'
  ':!triya/docs/releases/v0.2*'
  ':!triya/prompts/0*'
  ':!triya/patches/0001-seams.patch'
  ':!triya/patches/0002-cargo-lock.patch'
  ':!triya/ci/rename-triya-solid.sh'
)

# The environment name `triya-cad` in CLOUD-SETUP.md / setup-script.sh is the name of an existing
# Claude Code cloud environment, not the product: the patterns below never match it.
leftovers() {
  git grep -nIE "$OLD" -- . "${HISTORY[@]}" | grep -v 'triya-rename: keep' || true
}

if [ "$CHECK" -eq 1 ]; then
  left="$(leftovers)"
  if [ -n "$left" ]; then
    printf '%s\n' "$left" | head -50
    echo "::error::$(printf '%s\n' "$left" | wc -l) line(s) still name Triya CAD 3D or the old repository; run bash triya/ci/rename-triya-solid.sh"
    exit 1
  fi
  echo "rename check: no old product name or repository outside dated history"
  exit 0
fi

mapfile -d '' -t FILES < <(git grep -lIzE "$OLD" -- . "${HISTORY[@]}" || true)
changed=0
for f in "${FILES[@]}"; do
  [ -f "$f" ] && [ ! -L "$f" ] || continue
  perl -pi -e '
    next if /triya-rename: keep/;
    s{https://shubhs650\.github\.io/triya-cad-3d/}{https://triya-solid.openengtools.com/}g;
    s{shubhs650\.github\.io/triya-cad-3d}{triya-solid.openengtools.com}g;
    s{(?:shubhs650|<you>)/triya-cad-3d}{Triya-Labs/triya-solid}g;
    s{triya-cad-3d}{triya-solid}g;
    s{Triya CAD 3D}{Triya Solid}g;
    s{Triya CAD\b}{Triya Solid}g;
  ' "$f"
  changed=$((changed + 1))
done
echo "renamed in $changed file(s)"

# The seam patches quote the marker comments: regenerate them from the tree.
base="$(sed -nE 's/^BASE="\$\{1:-([^}]+)\}"$/\1/p' triya/ci/refresh-seam-patches.sh)"
if git rev-parse -q --verify "refs/tags/$base" >/dev/null; then
  bash triya/ci/refresh-seam-patches.sh "$base"
else
  echo "warning: tag $base missing locally (git tag $base <sha>); seam patches not refreshed" >&2
fi

left="$(leftovers)"
if [ -n "$left" ]; then
  echo "left for a person to decide (not matched by the rules above):"
  printf '%s\n' "$left"
fi
