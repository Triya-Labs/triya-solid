// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN T3.1 acceptance: the shipped B16.5 Class 150/300 and B36.10M tables (row counts, spot
//! values, provenance on every row) and the validator rules of `docs/standards-library.md` §4.

use std::collections::BTreeMap;

use triya_stdlib::{FlangeKind, TableSet, Verified};

/// NPS as a number, for ordering (`"1-1/4"` → 1.25).
fn nps_value(nps: &str) -> f64 {
    let mut total = 0.0;
    for part in nps.split('-') {
        total += match part.split_once('/') {
            Some((n, d)) => n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap(),
            None => part.parse::<f64>().unwrap(),
        };
    }
    total
}

/// At most `places` decimals (a re-keyed millimetre value, not a converted inch value).
fn decimals_at_most(x: f64, places: u32) -> bool {
    let k = f64::from(10u32.pow(places));
    ((x * k).round() - x * k).abs() < 1e-6
}

#[test]
fn b16_5_class_150_and_300_tables_are_complete() {
    let t = TableSet::embedded().unwrap();
    assert!(!t.is_illustrative());
    let b165 = t.flanges.iter().find(|t| t.is_for("B16.5")).unwrap();
    let count = |class: &str, kind: FlangeKind| b165.rows.iter().filter(|r| r.class == class && r.kind == kind).count();
    for class in ["150", "300"] {
        // NPS 1/2 … 24: 21 sizes (incl. 3-1/2 and 22) for WN, SO, blind and LJ; SW to NPS 3.
        for kind in [FlangeKind::Wn, FlangeKind::So, FlangeKind::Blind, FlangeKind::Lj] {
            assert_eq!(count(class, kind), 21, "Class {class} {kind:?}");
        }
        assert_eq!(count(class, FlangeKind::Sw), 8, "Class {class} SW");
        // Threaded: the same sizes but NPS 22.
        assert_eq!(count(class, FlangeKind::Th), 20, "Class {class} threaded");
    }
    assert_eq!(b165.rows.iter().filter(|r| r.class == "150" || r.class == "300").count(), 2 * (4 * 21 + 8 + 20));

    // NPS 4 Class 150 WN: B16.5's metric table gives OD 230 (the inch table's 9.00 in is 228.6),
    // 8 bolts 5/8 in on 190.5 in 3/4 in holes, tf 22.3, hub 135, Y 75, RF 157.2.
    let r = t.flange("4", "150", FlangeKind::Wn).unwrap();
    assert_eq!((r.od, r.bolt_circle, r.bolt_count, r.bolt_size.as_str()), (230.0, 190.5, 8, "5/8"));
    assert_eq!((r.bolt_hole, r.thickness, r.hub_od, r.length_through_hub, r.raised_face_d), (Some(19.1), 22.3, 135.0, 75.0, 157.2));
    assert!((r.od - 228.6).abs() < 1.5, "metric rounding of 9.00 in");
    assert_eq!(r.verified, Verified::TwoSource);
    // NPS 24 Class 300 WN: OD 915, 24 × 1-1/2 on 812.8.
    let r = t.flange("24", "300", FlangeKind::Wn).unwrap();
    assert_eq!((r.od, r.bolt_circle, r.bolt_count, r.bolt_size.as_str()), (915.0, 812.8, 24, "1-1/2"));
    // A slip-on has a bore over the pipe, a socket weld a socket, a blind no hub.
    assert_eq!(t.flange("2", "150", FlangeKind::So).unwrap().bore, Some(61.9));
    assert_eq!(t.flange("1", "300", FlangeKind::Sw).unwrap().socket_depth, Some(13.0));
    assert_eq!(t.flange("6", "300", FlangeKind::Blind).unwrap().hub_od, 0.0);
    // A threaded flange is the slip-on's forging with the pipe's thread for a bore.
    let (th, so) = (t.flange("2", "150", FlangeKind::Th).unwrap(), t.flange("2", "150", FlangeKind::So).unwrap());
    assert_eq!((th.od, th.thickness, th.hub_od, th.length_through_hub, th.bore), (so.od, so.thickness, so.hub_od, so.length_through_hub, Some(60.3)));
}

/// EN 1092-1 PN 6 to PN 100: the shipped sizes, spot values against the vendor tables (their C
/// and H count the raised face; these do not), and the size by DN or NPS.
#[test]
fn en_1092_1_tables() {
    let t = TableSet::embedded().unwrap();
    let en = t.flanges.iter().find(|t| t.is_for("EN 1092-1")).unwrap();
    let count = |class: &str, kind: FlangeKind| en.rows.iter().filter(|r| r.class == class && r.kind == kind).count();
    for (class, wn, so, th) in [
        ("PN6", 25, 15, 12),
        ("PN10", 25, 20, 12),
        ("PN16", 25, 24, 12),
        ("PN25", 24, 20, 12),
        ("PN40", 20, 20, 12),
        ("PN63", 17, 12, 11),
        ("PN100", 16, 12, 12),
    ] {
        let n = [FlangeKind::Wn, FlangeKind::Blind, FlangeKind::So, FlangeKind::Th].map(|k| count(class, k));
        assert_eq!(n, [wn, wn, so, th], "{class}");
    }
    // DN 100 PN 16, type 11: D 220, K 180, 8 × M16 in 18, C 20, H 52, N1 131, f1 3.
    let r = t.flange_in("EN 1092-1", "DN100", "PN16", FlangeKind::Wn).unwrap();
    assert_eq!((r.od, r.bolt_circle, r.bolt_count, r.bolt_size.as_str(), r.bolt_hole), (220.0, 180.0, 8, "M16", Some(18.0)));
    assert_eq!((r.thickness + r.raised_face_h, r.length_through_hub + r.raised_face_h, r.hub_od, r.raised_face_d), (20.0, 52.0, 131.0, 158.0));
    assert_eq!(r.verified, Verified::TwoSource);
    assert_eq!(t.flange_in("EN 1092-1", "4", "PN16", FlangeKind::Wn), Some(r));
    // DN 200 has 8 bolts at PN 10 and 12 at PN 16.
    let bolts = |pn: &str| t.flange_in("EN 1092-1", "8", pn, FlangeKind::Blind).unwrap().bolt_count;
    assert_eq!((bolts("PN10"), bolts("PN16")), (8, 12));
    // An EN size is never found without its standard's class, nor an ASME class in its table.
    assert!(t.flange_in("EN 1092-1", "4", "150", FlangeKind::Wn).is_none() && t.flange_in("B16.5", "4", "PN16", FlangeKind::Wn).is_none());
}

#[test]
fn b36_10_schedules_are_complete() {
    let t = TableSet::embedded().unwrap();
    let p = t.pipe("4", "STD").unwrap();
    assert_eq!((p.od, p.wall, p.dn), (114.3, 6.02, Some(100)));
    assert_eq!(t.pipe("4", "40").unwrap().wall, 6.02);
    assert_eq!(t.pipe("4", "XS").unwrap().wall, 8.56);
    assert_eq!(t.pipe("24", "STD").unwrap().wall, 9.53);
    assert_eq!(t.pipe("1/2", "160").unwrap().wall, 4.78);
    assert_eq!(t.pipe_schedules[0].rows.len(), 227);
    for nps in ["1/2", "3/4", "1", "1-1/4", "1-1/2", "2", "3", "4", "6", "8", "10", "12", "16", "24"] {
        for sch in ["STD", "XS", "40", "80"] {
            assert!(t.pipe(nps, sch).is_some(), "NPS {nps} {sch}");
        }
    }
}

#[test]
fn every_shipped_row_has_its_provenance() {
    let t = TableSet::embedded().unwrap();
    for r in t.flange_rows() {
        assert!(!r.source.is_empty() && r.verified != Verified::Unverified && r.verified != Verified::Illustrative, "{}", r.size_key());
        if r.verified == Verified::TwoSource {
            assert!(r.source.len() >= 2 && r.source[0] != r.source[1], "{}", r.size_key());
        }
    }
    for r in t.pipe_rows() {
        assert!(!r.source.is_empty() && r.verified != Verified::Unverified && r.verified != Verified::Illustrative, "{}", r.size_key());
    }
    // Class 150/300 (T3.1) is ≥ 90 % two-source; the high classes and B16.47 (T3.2) ≥ 60 %.
    let low = |r: &&triya_stdlib::FlangeRow| r.class == "150" || r.class == "300";
    let b165: Vec<_> = t.flanges.iter().filter(|x| x.is_for("B16.5")).flat_map(|x| &x.rows).filter(low).collect();
    let two = b165.iter().filter(|r| r.verified == Verified::TwoSource).count();
    assert!(two * 10 >= b165.len() * 9, "{two} of {} two-source Class 150/300 rows", b165.len());
    let two = t.flange_rows().filter(|r| r.verified == Verified::TwoSource).count();
    assert!(two * 10 >= t.flange_rows().count() * 6, "{two} of {} two-source flange rows", t.flange_rows().count());
}

#[test]
fn shipped_rows_pass_the_sanity_rules() {
    let t = TableSet::embedded().unwrap();
    // OD, bolt circle and bolt count do not decrease with NPS within a standard, class and kind.
    let mut groups: BTreeMap<(String, String, &str), Vec<_>> = BTreeMap::new();
    for (table, r) in t.flanges.iter().flat_map(|t| t.rows.iter().map(move |r| (t, r))) {
        let standard = table.standard.as_ref().map(|s| s.number.clone()).unwrap_or_default();
        groups.entry((standard, r.class.clone(), r.kind.code())).or_default().push(r);
        assert!(r.bolt_circle < r.od && (r.raised_face_d == 0.0 || r.raised_face_d < r.bolt_circle), "{}", r.size_key());
        let hole = r.bolt_hole.unwrap();
        assert!(r.hub_od < r.bolt_circle - hole && r.bolt_circle + hole < r.od, "{}: hub/holes/rim", r.size_key());
        for x in [r.od, r.bolt_circle, r.thickness, r.hub_od, r.raised_face_d, r.length_through_hub, hole] {
            assert!(decimals_at_most(x, 1), "{}: {x}", r.size_key());
        }
        assert!(r.bolt_size.starts_with('M') || r.bolt_size.chars().all(|c| c.is_ascii_digit() || c == '/' || c == '-'), "{}", r.bolt_size);
    }
    for ((standard, class, kind), mut rows) in groups {
        rows.sort_by(|a, b| nps_value(&a.nps).total_cmp(&nps_value(&b.nps)));
        for w in rows.windows(2) {
            let (a, b) = (w[0], w[1]);
            // B16.47 is not monotonic: Series A Cl 300 NPS 38 (OD 1170) is smaller than NPS 36
            // (1270), the sizes come from two older standards. Only B16.5 must grow.
            if standard.starts_with("B16.47") {
                continue;
            }
            assert!(
                b.od >= a.od && b.bolt_circle >= a.bolt_circle && b.bolt_count >= a.bolt_count,
                "{standard} Class {class} {kind}: {} → {}",
                a.nps,
                b.nps
            );
        }
    }
    for r in t.pipe_rows() {
        assert!(decimals_at_most(r.od, 1) && decimals_at_most(r.wall, 2), "{}", r.size_key());
    }
}

#[test]
fn fitting_tables_load_with_provenance_d1_7() {
    let t = triya_stdlib::TableSet::embedded().unwrap();
    let g = t.gasket("4", "150").unwrap();
    assert_eq!((g.sealing_id, g.sealing_od, g.centering_od, g.inner_ring_id), (127.0, 149.4, 174.8, Some(106.4)));
    let r = t.ring_groove("6", "600").unwrap();
    assert_eq!((r.ring.as_str(), r.pitch_d, r.depth, r.width), ("R45", 211.12, 7.92, 11.91));
    assert!(t.ring_groove("6", "150").is_none());
    let c = t.coupling("1", "3000").unwrap();
    assert!((c.od() - (33.925 + 2.0 * 5.35)).abs() < 1e-9 && c.full_length() == 39.0 && c.half_length() == 42.0, "{c:?}");
    let o = t.outlet("2", "std").unwrap();
    assert_eq!((o.height, o.base_d, o.verified), (38.1, 88.9, triya_stdlib::Verified::TwoSource));
    assert!(!t.is_illustrative());
}
