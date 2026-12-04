// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The drawing set (Plan-2 F2.4): which sheets a design's GA drawing holds, in which order, on
//! which paper, and the drawing list the GA sheet carries. One drawing holds the whole set, so
//! upstream numbers its sheets (`N OF M` in every title block) and `vessel.ga.export` writes them
//! as one PDF, a page a sheet, in this order.
//!
//! | role | sheet | when |
//! |---|---|---|
//! | `ga` | GA (an exchanger's with its TEMA data) | always |
//! | `orientation` | nozzle orientation | nozzles |
//! | `setting` | setting plan: saddles, anchor bolt holes, pull space | on saddles |
//! | `tubesheet` | tubesheet layout | exchangers |
//! | `baffles` | baffles and support plates | exchangers with plates |
//! | `bundle` | the tube bundle | exchangers |
//! | `nozzles` | nozzle details | nozzles |
//! | `supports` | support details (skirt, base ring, chairs, saddles, legs, lugs, brackets) | supports |

use serde::{Deserialize, Serialize};
use triya_drawing::model::{SheetSize, Table, TableKind};
use triya_drawing::tables::fit_columns;
use triya_drawing::vessel_views::VesselModel;
use triya_vessel::model::Orientation;

/// Every role a set may hold, in the set's order.
pub const ROLES: [&str; 8] = ["ga", "orientation", "setting", "tubesheet", "baffles", "bundle", "nozzles", "supports"];

/// A role's sheet name (what its tab and the drawing list say).
pub fn role_name(role: &str) -> Option<&'static str> {
    Some(match role {
        "ga" => "GA",
        "orientation" => "NOZZLE ORIENTATION",
        "setting" => "SETTING PLAN",
        "tubesheet" => "TUBESHEET LAYOUT",
        "baffles" => "BAFFLES AND SUPPORT PLATES",
        "bundle" => "TUBE BUNDLE",
        "nozzles" => "NOZZLE DETAILS",
        "supports" => "SUPPORT DETAILS",
        _ => return None,
    })
}

/// One sheet the set will hold.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Planned {
    pub role: String,
    pub name: String,
    pub size: String,
}

/// Support kinds that get a detail (their bodies drawn on the support sheet). Anchor chairs are
/// drawn in the skirt's base detail when the vessel has a skirt; a stiffening ring is a bar the
/// GA already names.
pub const DETAILED: [&str; 5] = ["saddle", "leg", "bracket", "anchor_chair", "lifting_lug"];

/// What the set holds for vessel `m`: the roles that apply and that `wanted` names (all when
/// `None`), the GA's paper `size` for the GA, A1 for the larger detail sheets, A3 for the
/// orientation (F1's).
pub fn plan(m: &VesselModel, exchanger: bool, plates: bool, size: SheetSize, wanted: Option<&[String]>) -> Vec<Planned> {
    let saddles = m.supports.iter().any(|g| g.kind == "saddle") && m.doc.global.orientation == Orientation::Horizontal;
    let skirt = m.r.stations.iter().any(|st| st.kind == "skirt");
    let supports = skirt || m.supports.iter().any(|g| DETAILED.contains(&g.kind));
    let applies = |role: &str| match role {
        "ga" => true,
        "orientation" | "nozzles" => !m.nozzles.is_empty(),
        "setting" => saddles,
        "tubesheet" | "bundle" => exchanger,
        "baffles" => exchanger && plates,
        "supports" => supports,
        _ => false,
    };
    ROLES
        .iter()
        .filter(|r| applies(r) && (**r == "ga" || wanted.is_none_or(|w| w.iter().any(|x| x == *r))))
        .map(|r| Planned {
            role: (*r).to_string(),
            name: role_name(r).unwrap_or("SHEET").to_string(),
            size: match *r {
                "ga" => size.name().to_string(),
                "orientation" => "A3".into(),
                _ => "A1".into(),
            },
        })
        .collect()
}

/// The drawing list: every printed sheet of the set, numbered as upstream numbers them.
pub fn drawing_list(number: &str, sheets: &[Planned]) -> Table {
    let mut t = Table::new(TableKind::Other, "DRAWING LIST", &["SHEET", "DRAWING NO.", "TITLE", "SIZE"], &[]);
    let n = sheets.len();
    for (i, p) in sheets.iter().enumerate() {
        t.rows.push(vec![format!("{} OF {n}", i + 1), number.to_string(), p.name.clone(), p.size.clone()]);
    }
    fit_columns(&mut t, 12.0, 90.0);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_numbers_the_sheets_in_order() {
        let p = vec![
            Planned { role: "ga".into(), name: "GA".into(), size: "A1".into() },
            Planned { role: "nozzles".into(), name: "NOZZLE DETAILS".into(), size: "A1".into() },
        ];
        let t = drawing_list("V-1-GA-001", &p);
        assert_eq!(t.rows[1], ["2 OF 2", "V-1-GA-001", "NOZZLE DETAILS", "A1"]);
        assert!(ROLES.iter().all(|r| role_name(r).is_some()));
    }
}
