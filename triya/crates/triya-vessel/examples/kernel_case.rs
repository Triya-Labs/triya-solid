// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 A.5: re-run a captured kernel case (`tests/kernel-cases/*.json`) on the current kernel.
//!
//! ```text
//! cargo run --release -p triya-vessel --example kernel_case -- tests/kernel-cases/<case>.json
//! ```
//!
//! Runs the case's commands one by one (each named on stderr with its time and outcome, so a
//! case that hangs shows where), then prints one JSON line with every step's time and outcome and
//! each body's measured volume.
#![allow(clippy::print_stderr)] // progress and measurements go to the test log

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::time::Instant;

fn main() {
    if let Err(e) = run() {
        eprintln!("kernel_case: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("usage: kernel_case <case.json>")?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let case: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS)?;
    let mut s = Session::default();
    let mut steps = Vec::new();
    let mut replies: Vec<Value> = Vec::new();
    let all = Instant::now();
    for (i, step) in case["commands"].as_array().ok_or("the case has no `commands` list")?.iter().enumerate() {
        let id = step["command"].as_str().unwrap_or("");
        let params = resolve(&step["params"], &replies);
        let t = Instant::now();
        let r = s.execute(id, &params);
        let secs = t.elapsed().as_secs_f64();
        let outcome = r.as_ref().map_or_else(|e| format!("error: {e}"), |_| "ok".into());
        eprintln!("step {i}: {id} {secs:.2} s {outcome}");
        steps.push(json!({"command": id, "s": secs, "outcome": outcome}));
        replies.push(r.unwrap_or(Value::Null));
    }
    let st = s.model.state();
    let bodies: Vec<Value> =
        st.bodies.iter().map(|b| json!({"name": b.name, "volume": solidcraft_engine::kernel::measure(&b.body).map(|m| m.volume).ok()})).collect();
    println!("{}", json!({"case": path, "total_s": all.elapsed().as_secs_f64(), "steps": steps, "bodies": bodies}));
    Ok(())
}

/// `"$ref:<step>.<field>"` strings take that earlier reply's field (as the vessel plans do).
fn resolve(v: &Value, replies: &[Value]) -> Value {
    match v {
        Value::String(t) => t
            .strip_prefix(triya_vessel::emit::REF)
            .and_then(|r| r.split_once('.'))
            .and_then(|(i, field)| replies.get(i.parse::<usize>().ok()?)?.get(field).cloned())
            .unwrap_or_else(|| v.clone()),
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve(x, replies)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), resolve(x, replies))).collect()),
        other => other.clone(),
    }
}
