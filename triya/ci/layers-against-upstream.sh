#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya CAD 3D contributors
#
# `cargo xtask layers`, judged against the upstream release Triya is based on.
#
# The layers check freezes how much app code names solidcore: it judges what a tree adds over its
# merge base with `origin/main`, or, with no git history, over upstream's
# `xtask/kernel-coupling.txt`. Neither fits the fork: our main lags upstream until a release is
# merged (every upstream reference since then looks new), and upstream lets that file go stale
# (v0.53.0's own code names more paths than it allows). Judged against the upstream tag, only what
# Triya adds counts: the seams and the overlay crates.
#
#   bash triya/ci/layers-against-upstream.sh v0.53.0
set -euo pipefail
base="${1:?usage: layers-against-upstream.sh <upstream tag>}"
# Point origin/main at the tag for this one check, then put it back as it was before
# any fetch here: other xtask checks read it too (a CI checkout has none, so they use their files).
before="$(git rev-parse -q --verify refs/remotes/origin/main || true)"
restore() {
  if [ -n "$before" ]; then git update-ref refs/remotes/origin/main "$before"; else git update-ref -d refs/remotes/origin/main; fi
}
trap restore EXIT
if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
  git fetch --quiet --unshallow
fi
if ! git rev-parse -q --verify "refs/tags/$base^{commit}" >/dev/null; then
  git fetch --quiet --no-tags https://github.com/tangency-labs/solidcraft.git "refs/tags/$base:refs/tags/$base"
fi
git update-ref refs/remotes/origin/main "$(git rev-parse "$base^{commit}")"
cargo xtask layers
