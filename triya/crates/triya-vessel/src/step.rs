// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! STEP per component (Plan-2 G.3, `vessel.export.step`): the vessel's bodies written as one
//! STEP file a group through upstream's `file.export_step {path, bodies}`.
//!
//! Groups (`by`):
//! - `component` (the default): an exchanger's components (`<tag> front`, `shell`, `rear`,
//!   `bundle`); a vessel without components by what its parts are: `shell` (the elements, with
//!   the nozzles joined into them), `nozzles` (separate necks, flanges and their details),
//!   `supports`, `internals` and `outfit`;
//! - `part`: one file per element or attachment (`V-101-N1.step`).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine::params::{bad, str_};

use crate::emit::CommandCall;
use crate::model::{AttachmentKind, VesselDoc};

/// Attachment kinds grouped as outfit.
const OUTFIT: [&str; 9] =
    ["nameplate", "earthing_boss", "davit_socket", "platform", "ladder", "fireproofing", "insulation_ring", "clip", "skirt_opening"];
/// At most this many files.
pub const MAX_FILES: usize = 600;

/// The part id a vessel body name starts with (`Vessel N1#detail stud 3` → `N1`).
fn part_of(body: &str) -> Option<&str> {
    let rest = body.strip_prefix("Vessel ")?;
    let first = rest.split(' ').next().unwrap_or(rest);
    let first = first.split('#').next().unwrap_or(first);
    Some(first.strip_prefix("HX-").unwrap_or(first))
}

/// A vessel body's group when the design has no components.
fn kind_group(doc: &VesselDoc, part: &str) -> &'static str {
    match doc.attachments.iter().find(|a| a.id == part) {
        Some(a) if matches!(a.kind, AttachmentKind::Nozzle { .. }) => "nozzles",
        Some(a) if a.kind.is_internal() => "internals",
        Some(a) if OUTFIT.contains(&a.kind.name()) => "outfit",
        Some(_) => "supports",
        None if doc.elements.iter().any(|e| e.id == part) => "shell",
        None => "other",
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(80).collect()
}

/// The vessel's bodies (world names) by group.
pub fn groups(s: &Session, doc: &VesselDoc, by_part: bool) -> BTreeMap<String, Vec<String>> {
    let frames = s.doc.body_frames_with_source(&s.model.state());
    let names: BTreeMap<u64, String> = s.doc.components.iter().map(|c| (c.id, c.name.clone())).collect();
    let in_components = frames.iter().any(|(_, def, comp, _, _)| *comp != 0 && def.starts_with("Vessel "));
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (world, def, comp, _, _) in &frames {
        let Some(part) = part_of(def) else { continue };
        let group = if by_part {
            part.to_string()
        } else if in_components {
            names.get(comp).cloned().unwrap_or_else(|| "other".into())
        } else {
            kind_group(doc, part).to_string()
        };
        out.entry(group).or_default().push(world.clone());
    }
    out
}

pub(crate) fn step_cmd(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.export.step";
    let dir = match p.get("dir") {
        Some(Value::String(_)) => str_(p, "dir").map(|d| d.trim_end_matches(['/', '\\']).to_string()).unwrap_or_default(),
        _ => return Err(bad(cmd, "`dir` is the folder to write the files in (`/downloads` in the browser)")),
    };
    if dir.is_empty() || dir.len() > 4000 {
        return Err(bad(cmd, "`dir` is the folder to write the files in"));
    }
    let by_part = match p.get("by") {
        None | Some(Value::Null) => false,
        Some(Value::String(b)) if b == "component" => false,
        Some(Value::String(b)) if b == "part" => true,
        Some(_) => return Err(bad(cmd, "`by` is component or part")),
    };
    let doc = crate::commands::stored_doc(s)?;
    let groups = groups(s, &doc, by_part);
    if groups.is_empty() {
        return Err(bad(cmd, "nothing is built: regenerate the vessel first"));
    }
    if groups.len() > MAX_FILES {
        return Err(bad(cmd, format!("{} files; at most {MAX_FILES}", groups.len())));
    }
    let tag = slug(&doc.id);
    let mut files = Vec::new();
    for (group, bodies) in &groups {
        let g = slug(group);
        // A component's name starts with the tag already (`V-101 shell`).
        let stem = if g.starts_with(&tag) { g.clone() } else { format!("{tag}-{g}") };
        let path = format!("{dir}/{stem}.step");
        let r = crate::commands::sub(s, &CommandCall { id: "file.export_step".into(), params: json!({"path": path, "bodies": bodies}) })?;
        files.push(json!({"group": group, "path": path, "bodies": bodies.len(), "bytes": r.get("bytes"), "warnings": r.get("warnings")}));
    }
    Ok(json!({"by": if by_part { "part" } else { "component" }, "files": files}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(part_of("Vessel N1#detail stud 3"), Some("N1"));
        assert_eq!(part_of("Vessel HX-TB row 3"), Some("TB"));
        assert_eq!(part_of("Body1"), None);
        assert_eq!(slug("V-101 bundle"), "v-101-bundle");
        assert_eq!(slug("  a//b "), "a-b");
    }
}
