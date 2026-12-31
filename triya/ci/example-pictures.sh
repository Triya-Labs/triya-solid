#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
# Triya Solid: draw the pictures on the Start page's example cards
# (triya/crates/triya-ui/examples/<sample>.png, 512 x 384, transparent) from the samples
# themselves, with the app's own renderer. The exchangers' shells are see-through, so that the
# bundle shows. Run it after a sample or an example (triya-ui/src/examples.rs) changed.
#
# Usage: triya/ci/example-pictures.sh <triya-cli> [<sample>...]     needs python3 with Pillow
set -euo pipefail

CLI="$1"; shift
OUT="$(git rev-parse --show-toplevel)/triya/crates/triya-ui/examples"
[ "$#" -gt 0 ] || set -- column nozzles vessel-b hx-aes hx-beu hx-akt
mkdir -p "$OUT"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

for sample in "$@"; do
  see_through=() lod=""
  case "$sample" in
    hx-*) lod='{"command": "hx.lod", "params": {"level": "full", "regenerate": false}},' ;;
  esac
  case "$sample" in
    hx-aes) see_through=(SH SC SCH FC FCH) ;;
    hx-beu) see_through=(SH SHH FCH FBH) ;;
    hx-akt) see_through=(SH KC KS KH FC FCH) ;;
  esac
  printf '{"commands": [{"command": "vessel.sample.open", "params": {"id": "%s"}}, %s {"command": "vessel.regenerate", "params": {}}]}' \
    "$sample" "$lod" > "$tmp/$sample.json"
  bodies=()
  for id in "${see_through[@]}"; do bodies+=(--body "Vessel $id:opacity=0.22"); done
  "$CLI" run "$tmp/$sample.json" --save "$tmp/$sample.sc" --quiet
  "$CLI" snapshot "$tmp/$sample.sc" --out "$tmp/$sample.png" --width 2400 --height 1800 --view iso \
    --no-grid --no-axes --transparent "${bodies[@]}" > /dev/null
  # The model fills the card: the empty margin goes, then it is fitted into 512 x 384.
  python3 - "$tmp/$sample.png" "$OUT/$sample.png" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGBA")
im = im.crop(im.getchannel("A").point(lambda a: 255 if a > 8 else 0).getbbox())
im.thumbnail((468, 344), Image.LANCZOS)
card = Image.new("RGBA", (512, 384), (0, 0, 0, 0))
card.paste(im, ((512 - im.width) // 2, (384 - im.height) // 2))
card.save(sys.argv[2], optimize=True)
PY
done
