<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# 1. Your first vessel

You build reference vessel A: a vertical vessel on a 2500 skirt, 1600 ID below a cone and 2200
ID above it, with an F&D top head, a manway, two lifting lugs and five nozzles. 24 actions,
about 15 minutes. (This is the same run as the recording on the release page and as the test
`triya-ui/tests/phase_c_exit.rs`.)

## Start from a template
1. On the toolbar click **Templates…** (or `Alt+T`). The gallery shows eight starting shapes:
   drum on a skirt, on legs, horizontal on saddles, column, jacketed reactor, knock-out drum, air
   receiver and storage vessel on lugs.
2. Keep **Vertical drum on a skirt**, type the inside diameter `1600` and click **Create**. The
   vessel appears with its heads, one course, a skirt, three nozzles and anchor chairs. With
   **Auto** ticked on the toolbar it regenerates by itself after every change; the status beside
   it says how long the last regeneration took.

## Build the stack
3. Click **+ Cylinder** on the toolbar: a course is added on top. In the inspector set its
   **Length** to `2500`. Each value in the inspector says where it comes from: typed, inherited
   from the element below, derived, or from a table.
4. Click **+ Cone** and set its upper end to `2200`. Click **+ Cylinder** again and set its
   length to `2000`: above the cone the course inherits the 2200.
5. Select the top head in the tree and click **+ F&D Head**: with a head selected, the quick-add
   head buttons change its type.
6. Select the skirt and set its **Height** to `2500`.

## Place a manway and lugs
7. Click **Manway** under *Place* on the toolbar. A ghost follows the pointer on the vessel;
   click the top head to drop it. Selected attachments get handles in the 3D view for elevation,
   angle, projection and tilt (`Shift` for coarser steps, `Ctrl`-drag copies). Nozzles start 200 mm
   out from the shell or head (250 mm from 20 in up); while placing, the toolbar's **Weld end**,
   **Pad** and **Square to surface** switches set the next ones.
8. Click **Lug** under *Place* and click the upper course. Right-click the new lug in the tree
   and choose **Mirror**: a second lug appears opposite.
9. The orientation wheel, at the end of the elevation strip, shows every shell attachment at its
   angle from plant north, clockwise; drag a mark to turn it. Clashes are ringed.

## Paste the nozzle schedule
10. Open the **Schedule** page and click **Paste from a spreadsheet…**. Paste rows copied from a
    datasheet (headings are recognised by name: nozzle or mark, size, rating, elevation,
    orientation, radius for head nozzles, service; sizes like `6"`, `NPS 1 1/2` or `DN150`):

    | Nozzle | Size | Rating | Elevation | Orientation | Radius | Service |
    | --- | --- | --- | --- | --- | --- | --- |
    | N1 | 6 | 150 | 600 | 0 | | Inlet |
    | N2 | 3 | 300 | 4500 | 90 | | Vapour out |
    | N3 | 2 | 150 | 3840 | 135 | | Level |
    | N4 | 2 | 300 | 2200 | 225 | | Temperature |
    | N5 | 2 | 150 | -400 | 270 | 400 | Drain |
    | M1 | 24 | 150 | | | | Manway |

11. Click **Add to the vessel**. Rows with an existing mark change that nozzle (the template's N1
    to N3, the manway M1); new marks add nozzles.

## Check and save
12. The **Checks** page lists clashes between attachments, nozzles too close to a girth seam
    (50 mm by default), flanges or bolts that touch the vessel (with the projection that clears
    them) and anything that could not be placed; click a row to select it.
13. **Regenerate** (`R`; `Shift+R` rebuilds every part) builds the solid. *Join nozzles* cuts
    each nozzle into its shell; untick it for a quicker look with nozzles as separate bodies.
14. Save with `Ctrl+S`. The design is an ordinary `.sc` file: the vessel model rides inside it,
    and it opens in plain SolidCraft with all its geometry.

Next: [An exchanger from its designation](02-exchanger.md).
