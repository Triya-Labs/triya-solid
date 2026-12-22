<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# ADR-0009: Weld beads on the 3D vessel are drawn, not built

**Status:** accepted 2026-12-22 (option U4 of the approved plan for the 1 January beta)

## Decision
The 3D view shows a weld bead at every joined nozzle (round the neck, and round each pad), every
girth seam (skirt to head included) and every seam of a plate layout. Triya works the beads out
itself, from the vessel document, as plain triangles (`triya-vessel::welds`, `triya-shapes::bead`),
and hands them to the view through a small slot in the engine
(`crates/engine/src/cmd/triya_extra/beads.rs`).

- **Display only.** They are in no model state: not in the timeline, the Browser, weights, the
  parts list, STEP or a drawing, and a click goes through them to the part behind.
- **Their size is for the picture**: a share of the thinner wall. It is not a weld size, is shown
  nowhere as a number and follows no code (owner decision O4: no calculated values).
- **Nothing is saved** but the switch `global.show_welds`, and that only when it is off. A design
  opens in unmodified SolidCraft as before, without the beads.
- A bead is drawn only where the last regeneration built what the document now says (the parts'
  fingerprints match), at the place its host body stands, while its hosts are shown.

## Why not SolidCraft's own welds (`weld.create`)
Tried on one 4 in radial nozzle on a cylinder, v0.69.1, debug build on 4 cores:

| way | time | result |
|---|---|---|
| `weld.create`, neck face and shell face picked | 30 s | refused: "an edge curve with no B-spline form has no exact record" |
| `weld.create`, both halves of the joint's edge picked | about 10 s | half the ring, reported as built |
| Triya's triangles | milliseconds | the whole ring, also after saving and opening the design |

A weld made that way would also be solved again each time a design opens, and would be a feature a
user has to keep. Worth another look when upstream's bead goes all the way round a nozzle.

## Consequences
- Four small seams and one new engine file to carry over at an upstream merge (`PATCHES.md` rows
  39 to 42).
- Inside welds, flange-to-neck welds, supports, and nozzles kept as separate bodies have no bead.
