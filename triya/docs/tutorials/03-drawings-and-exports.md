<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# 3. Drawings, weights and exports

You make the drawing set for a vessel, export it, and take off weights and material. About
15 minutes. Use the vessel from tutorial 1, or open the sample *Process vessel on a skirt*
(**Samples…**).

## The drawing set
1. Open the **Drawing** page. Pick the sheet size (A1 by default) and click **Generate**. Triya
   lays out the general arrangement (elevation, plan, section, dimensions, nozzle schedule, bill
   of materials, design data, notes, revisions and the title block) and the other sheets of the
   set: nozzle orientation, nozzle and support details, and for an exchanger the setting plan,
   tubesheet layout, baffles and support plates, and tube bundle.
   The page shows a preview; **Open large** enlarges it.
2. To edit the set, click **Workspace ▾** at the top left and choose **Drawing**. It is an
   ordinary drawing: move a dimension, add a note, change the title block. The same button brings
   you back to **Design**. After you change the vessel, click **Update** on the Drawing page: the
   drawing follows and keeps your hand edits.
3. *Export* on the Drawing page writes **SVG**, **DXF** or **PDF** (one page a sheet). The
   Drawing workspace's own export also writes PNG.

## Weights and centres of gravity
4. **Tables ▾ → Weights and CoG** lists the empty, operating, test, lifting and (exchangers)
   bundle weights, each with its centre of gravity and its difference from the handbook sum of
   the parts. Operating weight includes insulation (`global.insulation_density_kg_m3`) and the
   contents you list under *Contents* (density and level).

## Take-off, datasheet, STEP
5. **Export ▾** on the toolbar:
   - *BOM (CSV)* - one line a part, with its measured and handbook weights;
   - *Material take-off (Excel / CSV)* - grouped by stock: plate by thickness, pipe by size and
     schedule, flanges, bolting, structural sections;
   - *Datasheet (CSV / Excel)* - the whole vessel as rows a spreadsheet can change; *Import
     datasheet…* reads it back (one undo step);
   - *STEP per component* - one STEP file a component (or a part) into a folder; in the browser
     the files go to your downloads.

Next: [Samples, scripts and AI agents](04-samples-and-scripts.md).
