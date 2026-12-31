// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Incremental regeneration (Plan-2 B.4): which parts of a vessel need building again.
//!
//! A vessel is built as parts: each shell element (its own body), each nozzle (cut into its
//! host's body, or a separate body), each support or detail (bodies of their own). Every part
//! gets a fingerprint of everything it is built from: an element, the commands that draw, revolve
//! and drill it; a nozzle, its resolved geometry, whether nozzles are joined and its host's
//! fingerprint; a support, its resolved parts. `vessel.regenerate` keeps a part whose
//! fingerprint is unchanged and whose features are all still in the timeline, and rebuilds the
//! rest, with two rules from the joins: a nozzle cut into its host that is rebuilt or removed
//! takes the host with it (the old hole is in the host's body), and a rebuilt host takes every
//! nozzle on it. So moving one nozzle rebuilds that nozzle's host and the nozzles on it, and
//! nothing else. A nozzle on a nozzle is cut into that one's neck, so to it the other is the host.
//!
//! The fingerprint is FNV-1a (64-bit) over a stable text of the inputs (`Debug` of the resolved
//! geometry, JSON of the planned commands): the same inputs give the same fingerprint in every
//! build and on every platform, which `std`'s hasher does not promise.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::emit::{self, CommandCall};
use crate::eval::{Resolved, Station};
use crate::model::VesselDoc;
use crate::nozzle::NozzleGeom;
use crate::storage::PartRecord;

/// FNV-1a over the pieces, each followed by a separator byte.
pub fn fingerprint(pieces: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in pieces {
        for b in p.bytes().chain(std::iter::once(0x1f)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// What builds a shell element.
pub struct ElementPlan {
    pub calls: Vec<CommandCall>,
    /// Then what the element hooks add ([`crate::ext`]).
    pub extra: Vec<CommandCall>,
    pub fp: u64,
}

/// What builds the shell element `st`, and its fingerprint.
pub fn element(doc: &VesselDoc, r: &Resolved, st: &Station) -> crate::Result<ElementPlan> {
    let mut calls = emit::plan_station(st, r, 0)?;
    // A skirt's openings are cut in its own plan (Plan-2 D2.1).
    calls.extend(crate::outfit::skirt_cuts(doc, r, st));
    let extra = crate::ext::element(doc, r, st)?;
    let text = serde_json::to_string(&calls.iter().chain(&extra).map(|c| json!([c.id, c.params])).collect::<Vec<_>>())?;
    let fp = fingerprint(&["element", &st.id, &text]);
    Ok(ElementPlan { calls, extra, fp })
}

/// The fingerprint of nozzle `g` as resolved, joined into a host with the fingerprint `host_fp` or
/// built as a separate body.
pub fn nozzle(g: &NozzleGeom, join: bool, host_fp: u64) -> u64 {
    fingerprint(&["nozzle/2", &format!("{g:?}"), if join { "join" } else { "separate" }, &format!("{host_fp:016x}")])
}

/// One part as this regeneration would build it.
#[derive(Clone, Debug, PartialEq)]
pub struct PartPlan {
    pub id: String,
    pub fp: u64,
    /// For a nozzle: the element (or the nozzle) it sits on.
    pub host: Option<String>,
}

/// The parts to keep as they are: unchanged fingerprint, every feature still in the timeline,
/// not forced, and not pulled in by the join rules (see the module docs). `alive` says whether a
/// feature still exists.
pub fn keep(previous: &BTreeMap<String, PartRecord>, now: &[PartPlan], full: bool, alive: &dyn Fn(u64) -> bool) -> BTreeSet<String> {
    let mut keep: BTreeSet<String> = BTreeSet::new();
    if full {
        return keep;
    }
    for p in now {
        if let Some(rec) = previous.get(&p.id)
            && rec.fp == p.fp
            && rec.features.iter().all(|f| alive(*f))
        {
            keep.insert(p.id.clone());
        }
    }
    loop {
        let mut changed = false;
        // A joined nozzle rebuilt or gone: its host goes too.
        for (id, rec) in previous {
            if !keep.contains(id)
                && let Some(h) = &rec.joined_to
            {
                changed |= keep.remove(h);
            }
        }
        // A rebuilt host: every nozzle on it goes too.
        for p in now {
            if let Some(h) = &p.host
                && !keep.contains(h)
            {
                changed |= keep.remove(&p.id);
            }
        }
        if !changed {
            return keep;
        }
    }
}

/// Cancelling a running regeneration, by the thread it runs on: a window runs it on a worker
/// thread and cancels that thread's run; parallel runs on other threads go on. A cancelled run
/// stops at the next part and fails, and `Session::execute` leaves the design as it was.
pub mod cancel {
    use std::sync::Mutex;
    use std::thread::ThreadId;

    static CANCELLED: Mutex<Vec<ThreadId>> = Mutex::new(Vec::new());

    /// Ask the regeneration running (or about to run) on `thread` to stop.
    pub fn request(thread: ThreadId) {
        if let Ok(mut v) = CANCELLED.lock()
            && !v.contains(&thread)
        {
            v.push(thread);
        }
    }

    /// Whether this thread's run was asked to stop.
    pub fn requested() -> bool {
        let me = std::thread::current().id();
        CANCELLED.lock().map(|v| v.contains(&me)).unwrap_or(false)
    }

    /// Forget a request for this thread (its run has ended).
    pub fn clear() {
        let me = std::thread::current().id();
        if let Ok(mut v) = CANCELLED.lock() {
            v.retain(|t| *t != me);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(fp: u64, features: &[u64], joined_to: Option<&str>) -> PartRecord {
        PartRecord { fp, features: features.to_vec(), joined_to: joined_to.map(str::to_string), report: serde_json::Value::Null }
    }

    fn plan(id: &str, fp: u64, host: Option<&str>) -> PartPlan {
        PartPlan { id: id.into(), fp, host: host.map(str::to_string) }
    }

    #[test]
    fn a_moved_joined_nozzle_takes_its_host_and_its_neighbours_only() {
        let previous: BTreeMap<String, PartRecord> = [
            ("E1".to_string(), rec(1, &[1, 2], None)),
            ("E2".to_string(), rec(2, &[3, 4], None)),
            ("N1".to_string(), rec(10, &[5], Some("E2"))),
            ("N2".to_string(), rec(11, &[6], Some("E2"))),
            ("N3".to_string(), rec(12, &[7], Some("E1"))),
            ("S1".to_string(), rec(20, &[8], None)),
        ]
        .into();
        let now = [
            plan("E1", 1, None),
            plan("E2", 2, None),
            plan("N1", 99, Some("E2")),
            plan("N2", 11, Some("E2")),
            plan("N3", 12, Some("E1")),
            plan("S1", 20, None),
        ];
        let k = keep(&previous, &now, false, &|_| true);
        assert_eq!(k.into_iter().collect::<Vec<_>>(), ["E1", "N3", "S1"]);
        // A separate (not joined) nozzle moved: only itself.
        let mut sep = previous.clone();
        if let Some(n) = sep.get_mut("N1") {
            n.joined_to = None;
        }
        let k = keep(&sep, &now, false, &|_| true);
        assert_eq!(k.into_iter().collect::<Vec<_>>(), ["E1", "E2", "N2", "N3", "S1"]);
        // A removed joined nozzle takes its host; a deleted feature, its part; `full`, all.
        let k = keep(&previous, &now[..1].iter().chain(&now[2..]).filter(|p| p.id != "N3").cloned().collect::<Vec<_>>(), false, &|_| true);
        assert!(!k.contains("E1") && k.contains("S1"), "{k:?}");
        let k = keep(&previous, &now, false, &|f| f != 8);
        assert!(!k.contains("S1") && k.contains("E1"));
        assert!(keep(&previous, &now, true, &|_| true).is_empty());
    }

    #[test]
    fn fingerprints_are_stable() {
        assert_eq!(fingerprint(&[]), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fingerprint(&["ab", "c"]), fingerprint(&["a", "bc"]));
        assert_eq!(fingerprint(&["vessel"]), fingerprint(&["vessel"]));
    }
}
