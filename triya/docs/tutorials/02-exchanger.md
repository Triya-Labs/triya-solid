<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# 2. An exchanger from its designation

You make a TEMA AES exchanger, 600 mm shell ID with tubes 4000 mm long, look at its bundle and pull
it. About 15 minutes.

## Type the designation
1. On the toolbar click **Exchanger…**. Type the designation `AES` and the size `600-4000`
   (shell inside diameter and tube length, mm). For a kettle give the port and kettle diameters:
   `AKT 400/700-3000`. Click **Create**.
2. Triya composes the front head (A: channel with a removable cover), the shell (E: one pass),
   the rear head (S: floating head with a split backing ring), the tubesheets, the tube bundle,
   baffles, tie rods, default nozzles and two saddles. Every value is a derived default you can
   change; the inspector marks them as such.

Fronts A B C N D, shells E F G H J K X and rears L M N P S T U W are all supported. Some
combinations are refused with a reason (a C front with a fixed rear, a one-pass floating head).

## The tube bundle
3. Open the **Bundle** page (beside *Schedule*). It shows the tubesheet layout: tube count,
   holes per pass, tie rods, the baffles' cut and spacing, and the bundle's weight.
4. Pick a tool after *Click to* (Plug, Tie rod, Dummy, Remove) and click holes to change them.
   **Clear edits** puts every hole back to the layout's own.
5. *Detail* switches the level the solid is built at: **Envelope** (the bundle as one cylinder,
   instant), **Outline** (every tube as a rod, for reviews) or **Full** (every tube hollow and
   every hole cut, for STEP export and clash checks; slow on big bundles).

## Pull the bundle
6. The exchanger is split into components (front, shell, rear and bundle), and a removable
   bundle sits on a slider joint in the design's assembly. The command `hx.pull` (from a script or
   an AI agent, tutorial 4) slides it out in steps, reports any overlap on the way and how far the
   bundle actually moved.

## Change it
7. The **JSON** page shows the exchanger block (designation, sizes, tubes, baffles). To try
   another type or size, click **Exchanger…** again with the new designation: it replaces the
   exchanger in one undo step. From a script, `hx.set {"fields": {...}}` changes single fields
   and composes the stack again; the bundle, baffles and nozzles follow.

Next: [Drawings, weights and exports](03-drawings-and-exports.md).
