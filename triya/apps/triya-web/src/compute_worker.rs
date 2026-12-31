// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
// Copied from SolidCraft v0.78.0 apps/solidcraft-web (MIT OR Apache-2.0, © SolidCraft contributors). Modified by Triya Solid: the app's files are triya-web*, its library is triya_web; it runs vessel regenerations too.
//! The Forms compute worker: the app's own wasm, run in a dedicated worker.
//!
//! `compute-worker.js` loads the page's wasm-bindgen script and instantiates the page's compiled
//! wasm in a worker (`form_check_worker.rs` starts it), so the browser downloads and compiles the
//! app once. Its `main` comes here first: in a worker this answers the page's Form CAD checks,
//! combined previews and transforms, and never builds the UI or asks for a GPU.

use solidcraft_engine::forms_prototype::BrowserTransform;
use solidcraft_engine::forms_prototype::validation::BrowserCheck;
use solidcraft_ui_egui::forms_prototype::BrowserPreview;
use solidcraft_ui_egui::preview::BrowserGearPreview;
use std::cell::Cell;
use triya_web::{Kind, MAX_REFUSAL, cut, frame, frame_bytes, read, stage};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

thread_local! {
    /// The vessel job running now, whose stages go to the page.
    static VESSEL_JOB: Cell<u64> = const { Cell::new(0) };
}

/// Send the page the stage a vessel regeneration reached: the page is on another thread, so it
/// draws it at once, while this one goes on building.
fn send_stage(done: usize, total: usize, label: &str) {
    let id = VESSEL_JOB.get();
    if id != 0
        && let Ok(scope) = js_sys::global().dyn_into::<DedicatedWorkerGlobalScope>()
        && let Ok(bytes) = frame(Kind::Stage, id, &stage(done, total, label))
    {
        let _ = scope.post_message(&js_sys::Uint8Array::from(bytes.as_slice()));
    }
}

/// Run a vessel command: its finished vessel, or its own message when it fails.
fn vessel(worker: &mut triya_vessel::ahead::Worker, id: u64, input: &[u8]) -> (Kind, Vec<u8>) {
    VESSEL_JOB.set(id);
    let answer = worker.answer(input);
    VESSEL_JOB.set(0);
    match answer {
        Ok(reply) => (Kind::Vesseled, reply),
        Err(error) => {
            let message = error.to_string();
            (Kind::Refused, if message.is_empty() { b"failed".to_vec() } else { cut(&message, MAX_REFUSAL).as_bytes().to_vec() })
        }
    }
}

/// Run as the compute worker when this wasm was started in a dedicated worker; false in a page.
pub(crate) fn start() -> bool {
    let Ok(scope) = js_sys::global().dyn_into::<DedicatedWorkerGlobalScope>() else { return false };
    // History commands evaluated ahead of the page keep one session here from request to request
    // (`ahead_worker.rs` gives them a worker of their own).
    let mut mirror = solidcraft_engine::browser_ahead::Mirror::default();
    // Vessel regenerations (`vessel_worker.rs`), likewise in a worker of their own.
    let mut vessels = triya_vessel::ahead::Worker::default();
    triya_vessel::commands::progress::listen(send_stage);
    let reply = scope.clone();
    let receive = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let handled = (|| -> Result<Vec<u8>, String> {
            let bytes = frame_bytes(event.data()).map_err(str::to_owned)?;
            let (kind, id, input) = read(&bytes).map_err(str::to_owned)?;
            let (kind, response) = match kind {
                Kind::Mesh => (Kind::Meshed, triya_web::mesh_wire::generate(input).ok_or("invalid mesh batch")?),
                Kind::Check => (Kind::Checked, BrowserCheck::run(input).map_err(|error| error.to_string())?),
                Kind::Preview => (Kind::Previewed, BrowserPreview::run(input)?),
                Kind::Transform => (Kind::Transformed, BrowserTransform::run(input).map_err(|error| error.to_string())?),
                Kind::Gear => (Kind::GearPreviewed, BrowserGearPreview::run(input)?),
                Kind::Ahead => (Kind::Aheaded, mirror.answer(input).map_err(|error| error.to_string())?),
                Kind::Vessel => vessel(&mut vessels, id, input),
                _ => return Err("unexpected Form CAD worker request".into()),
            };
            frame(kind, id, &response).map_err(str::to_owned)
        })();
        let output = handled.or_else(|_| frame(Kind::Failed, 0, &[]));
        if let Ok(bytes) = output
            && reply.post_message(&js_sys::Uint8Array::from(bytes.as_slice())).is_ok()
        {
            return;
        }
        reply.close();
    })
    .into_js_value();
    scope.set_onmessage(Some(receive.unchecked_ref()));
    if let Ok(ready) = frame(Kind::Ready, 0, &[])
        && scope.post_message(&js_sys::Uint8Array::from(ready.as_slice())).is_ok()
    {
        return true;
    }
    scope.close();
    true
}
