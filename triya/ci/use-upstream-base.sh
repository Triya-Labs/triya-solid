#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya CAD 3D contributors
#
# Makes upstream's ratchet checks judge only what Triya adds: points `origin/main` at the upstream
# release Triya is based on. For CI checkouts; on a dev clone the next `git fetch` puts it back.
#
# `cargo xtask layers`, `app-geometry`, `ui-text-ids` and `mesh-decisions` judge what a tree adds
# over `git merge-base HEAD origin/main`, else `HEAD~1`, else (layers) upstream's
# `xtask/kernel-coupling.txt`. None fits the fork: our main lags upstream until a release is
# merged, so every upstream change since then looks new, and upstream lets that file go stale
# (v0.53.0's own code names 3 more solidcore paths than it allows). Against the upstream tag only
# the seams and the overlay crates count.
#
#   bash triya/ci/use-upstream-base.sh v0.55.0 && cargo xtask layers
set -euo pipefail
base="${1:?usage: use-upstream-base.sh <upstream tag>}"
if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
  git fetch --quiet --unshallow
fi
if ! git rev-parse -q --verify "refs/tags/$base^{commit}" >/dev/null; then
  git fetch --quiet --no-tags https://github.com/tangency-labs/solidcraft.git "refs/tags/$base:refs/tags/$base"
fi
git update-ref refs/remotes/origin/main "$(git rev-parse "$base^{commit}")"
echo "origin/main -> $base ($(git rev-parse --short "$base^{commit}")): upstream's ratchet checks judge what Triya adds"
