// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A vessel command worked out in another instance of the app: the web app's own worker, which
//! runs the same wasm beside the page. The browser has no threads, so this is how it gets what
//! the desktop gets from a scratch session on a thread: the page goes on drawing (and orbiting)
//! while the worker regenerates, then takes the finished design in.
//!
//! 1. The page writes a [`request`]: the command, its parameters and the design as it stands (with
//!    its evaluated model when the worker has not seen it).
//! 2. The worker's [`Worker::answer`] runs the command on that design and replies with the design it
//!    ends with, that design's evaluated model and the command's own reply.
//! 3. The page reads the reply ([`read`]), brings in what the person changed in the vessel
//!    meanwhile ([`Computed::rebase`]), makes the new bodies' pictures a few at a time
//!    ([`Computed::warm`]) and runs the command for real between [`Computed::offer`] and
//!    [`withdraw`]: the command takes the finished design instead of building it, and its
//!    evaluation takes every feature's result whose inputs match (`Model::prime`).
//!
//! So on the page it is the ordinary command, with its undo step, journal entry and reply. An offer
//! is taken only by the command it was made for, on the design it was made from; anything else runs
//! as if there were no offer. Bytes from the other side are read as hostile: bounded, and refused
//! with an error, never a panic.

use std::cell::RefCell;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use solidcraft_engine::doc::display_quality::DisplayQuality;
use solidcraft_engine::doc::{Document, Model, SavedModel};
use solidcraft_engine::io;
use solidcraft_engine::kernel::{self, Validation};
use solidcraft_engine::{EngineError, Session};

use crate::storage;

const REQUEST_MAGIC: &[u8; 4] = b"TVQ1";
const REPLY_MAGIC: &[u8; 4] = b"TVR1";
/// Largest request: the design and, for a worker that has not seen it, its model.
pub const MAX_REQUEST: usize = 512 << 20;
/// Largest reply: the design the command ends with, its model and the command's reply.
pub const MAX_REPLY: usize = 1 << 30;
/// Largest JSON part of a request or a reply.
const MAX_HEAD: usize = 64 << 20;
/// The commands a worker runs.
pub const COMMANDS: &[&str] = &["vessel.regenerate"];

/// What a request says besides the design.
#[derive(Serialize, Deserialize)]
struct Order {
    command: String,
    params: Value,
    /// The page's geometry checks: a result evaluated under another mode is not taken up.
    validation: Validation,
    /// The page's "heal tolerance defects" preference, likewise.
    heals: bool,
    /// Where new geometry goes.
    component: u64,
    occurrence: Option<Vec<u64>>,
}

fn bad(message: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("the background worker: {message}"))
}

fn join(magic: &[u8; 4], head: &impl Serialize, design: &[u8], limit: usize) -> solidcraft_engine::Result<Vec<u8>> {
    let head = serde_json::to_vec(head).map_err(bad)?;
    if head.len() > MAX_HEAD {
        return Err(bad("the command's text is too long to send"));
    }
    let length = u32::try_from(head.len()).map_err(bad)?;
    let mut bytes = Vec::with_capacity(8 + head.len() + design.len());
    bytes.extend(magic);
    bytes.extend(length.to_le_bytes());
    bytes.extend(head);
    bytes.extend(design);
    if bytes.len() > limit {
        return Err(bad("the design is too large to send"));
    }
    Ok(bytes)
}

fn split<'a>(magic: &[u8; 4], bytes: &'a [u8], limit: usize) -> solidcraft_engine::Result<(&'a [u8], &'a [u8])> {
    if bytes.len() > limit {
        return Err(bad("a message past the size limit"));
    }
    let rest = bytes.strip_prefix(magic.as_slice()).ok_or_else(|| bad("not a message of this build"))?;
    let (length, rest) = rest.split_first_chunk::<4>().ok_or_else(|| bad("a message cut short"))?;
    let length = u32::from_le_bytes(*length) as usize;
    if length > MAX_HEAD {
        return Err(bad("a message past the size limit"));
    }
    rest.split_at_checked(length).ok_or_else(|| bad("a message cut short"))
}

/// A design for the instance next door, not for a disk: written at the fastest level.
fn pack(doc: &Document, model: Option<&SavedModel>) -> solidcraft_engine::Result<Vec<u8>> {
    let fastest = *io::SAVED_MODEL_LEVELS.start();
    io::with_saved_model_level(Some(fastest), || io::write_design_container_with_cache(doc, io::DesignCompression::Fast, None, model)).map_err(bad)
}

/// The request for running `command` on `s`'s design in the worker. `with_model`: send the
/// evaluated model too, for a worker that did not build this design itself (else it would build
/// all of it again to change one part).
pub fn request(s: &Session, command: &str, params: &Value, with_model: bool) -> solidcraft_engine::Result<Vec<u8>> {
    if !COMMANDS.contains(&command) {
        return Err(bad(format!("`{command}` is not one it runs")));
    }
    let order = Order {
        command: command.to_string(),
        params: params.clone(),
        validation: s.model.validation(),
        heals: kernel::heals_tolerance_defects(),
        component: s.active_component,
        occurrence: s.active_occurrence_path.clone(),
    };
    let model = if with_model { s.model.saved(&s.doc) } else { None };
    // Ids start past every one the design gave out, undone steps included, as an edit's do.
    let next_id = s.undo.iter().chain(&s.redo).map(|step| step.doc.next_id).fold(s.doc.next_id, u64::max);
    let design = if next_id == s.doc.next_id {
        pack(&s.doc, model.as_ref())?
    } else {
        let mut doc = (*s.doc).clone();
        doc.next_id = next_id;
        pack(&doc, model.as_ref())?
    };
    join(REQUEST_MAGIC, &order, &design, MAX_REQUEST)
}

/// The worker's side: a session it keeps from one request to the next, so the parts a request
/// leaves as they were come from its own evaluation instead of being built again.
#[derive(Default)]
pub struct Worker(Option<Session>);

impl Worker {
    /// Run a [`request`]'s command and reply with the design it ends with, its model and the
    /// command's reply. A command that fails is an error with the command's own message.
    pub fn answer(&mut self, request: &[u8]) -> solidcraft_engine::Result<Vec<u8>> {
        let (order, design) = split(REQUEST_MAGIC, request, MAX_REQUEST)?;
        let order: Order = serde_json::from_slice(order).map_err(bad)?;
        if !COMMANDS.contains(&order.command.as_str()) {
            return Err(bad("a command it does not run"));
        }
        if kernel::heals_tolerance_defects() != order.heals {
            kernel::set_heals_tolerance_defects(order.heals);
        }
        let (doc, saved) = io::read_design_with_model(design).map_err(bad)?;
        // A session of its own each time but for the model: no history to grow with.
        let mut s = Session::default();
        if let Some(before) = self.0.take() {
            s.model = before.model;
        }
        s.set_validation(order.validation);
        if let Some(model) = saved.and_then(|saved| Model::adopt_whole(&doc, &saved).ok()) {
            s.model.prime(&model);
        }
        s.doc = Arc::new(doc);
        s.active_component = order.component;
        s.active_occurrence_path = order.occurrence;
        s.refresh();
        s.model.unprime();
        let reply = s.execute(&order.command, &order.params);
        s.undo.clear();
        let done = reply.and_then(|reply| {
            let saved = s.model.saved(&s.doc).ok_or_else(|| bad("the design has no model to send back"))?;
            // What the command hid is the session's, not the design's: sent beside it.
            let reply = Reply { reply, hidden_joints: s.visibility.hidden_joints.clone() };
            join(REPLY_MAGIC, &reply, &pack(&s.doc, Some(&saved))?, MAX_REPLY)
        });
        self.0 = Some(s);
        done
    }
}

#[derive(Serialize, Deserialize)]
struct Reply {
    reply: Value,
    hidden_joints: Vec<u64>,
}

/// What a worker's reply holds: the finished design, its evaluated model and the command's reply.
pub struct Computed {
    doc: Document,
    model: Model,
    reply: Value,
    /// The joints the command made and hid (an exchanger's bundle slider).
    hidden_joints: Vec<u64>,
    /// The bodies whose pictures [`Self::warm`] has made.
    warmed: usize,
}

/// Read a worker's reply.
pub fn read(reply: &[u8]) -> solidcraft_engine::Result<Computed> {
    let (head, design) = split(REPLY_MAGIC, reply, MAX_REPLY)?;
    let head: Reply = serde_json::from_slice(head).map_err(bad)?;
    let (doc, saved) = io::read_design_with_model(design).map_err(bad)?;
    let saved = saved.ok_or_else(|| bad("a reply without a model"))?;
    let model = Model::adopt_whole(&doc, &saved).map_err(bad)?;
    Ok(Computed { doc, model, reply: head.reply, hidden_joints: head.hidden_joints, warmed: 0 })
}

/// Whether `a` and `b` are the same design but for the vessel's own data (its document and what
/// was built from it) and the id counter.
pub fn same_but_for_vessel(a: &Document, b: &Document) -> bool {
    let strip = |d: &Document| {
        let mut d = d.clone();
        d.metadata.remove(storage::METADATA_KEY);
        for i in 1..=storage::MAX_CHUNKS {
            d.metadata.remove(&storage::chunk_key(i));
        }
        d.plugin_data.retain(|k, _| !k.starts_with("triya/"));
        d.next_id = 0;
        d
    };
    strip(a) == strip(b)
}

impl Computed {
    /// Make what the view draws the next body from (its display plan, mesh and box); false when
    /// every body has it. One body a call, so a page can spread them over frames: made in the first
    /// frame that shows the design instead, they hold that frame for all of them together.
    pub fn warm(&mut self, quality: DisplayQuality) -> bool {
        let state = self.model.state();
        let Some(body) = state.bodies.get(self.warmed) else { return false };
        self.warmed += 1;
        // The plan first: at Normal quality the mesh takes it.
        body.warm_plan_in_place(quality);
        let _ = body.mesh_in_place();
        let _ = body.mesh_bounds();
        let _ = body.gpu_plan_at(quality);
        let _ = body.plan_mesh_in_place_at(quality);
        true
    }

    /// `(bodies whose pictures are made, bodies in all)`.
    pub fn warmed(&self) -> (usize, usize) {
        (self.warmed, self.model.state().bodies.len())
    }

    /// The vessel was edited while the worker built the one it was sent: keep the edited vessel,
    /// with the finished geometry and the record of what it was built from, so the next
    /// regeneration builds only the edited parts. The session's design must differ from the one
    /// sent only in the vessel ([`same_but_for_vessel`]).
    pub fn rebase(&mut self, now: &Session) -> solidcraft_engine::Result<()> {
        let edited = storage::load(now)?;
        let mut s = Session::default();
        s.doc = Arc::new(std::mem::take(&mut self.doc));
        let merged = storage::load(&s).and_then(|built| {
            let mut doc = edited.doc;
            for a in &mut doc.attachments {
                if let Some(b) = built.doc.attachments.iter().find(|b| b.id == a.id) {
                    a.flags = b.flags;
                }
            }
            storage::store(&mut s, &doc, &built.generated)
        });
        self.doc = Arc::unwrap_or_clone(s.doc);
        merged
    }

    /// Offer the finished design to `command`, about to run on `s`: it takes it instead of
    /// building, and the evaluation takes the worker's results. [`withdraw`] after it ran.
    pub fn offer(&self, s: &mut Session, command: &str, params: &Value) {
        s.model.prime(&self.model);
        let offer = Offer {
            command: command.to_string(),
            params: params.clone(),
            base: s.doc.clone(),
            doc: self.doc.clone(),
            reply: self.reply.clone(),
            hidden_joints: self.hidden_joints.clone(),
        };
        OFFER.with(|o| *o.borrow_mut() = Some(offer));
    }
}

struct Offer {
    command: String,
    params: Value,
    /// The design the offer was made on.
    base: Arc<Document>,
    doc: Document,
    reply: Value,
    hidden_joints: Vec<u64>,
}

thread_local! {
    static OFFER: RefCell<Option<Offer>> = const { RefCell::new(None) };
}

/// The end of an offer; false when no command looked at it (the app refused to run it now).
pub fn withdraw(s: &mut Session) -> bool {
    s.model.unprime();
    OFFER.with(|o| o.borrow_mut().take()).is_none()
}

/// Inside a command's run: its finished design, when one was offered for exactly this run. The
/// design becomes the session's, and the command's reply is returned.
pub(crate) fn take(s: &mut Session, command: &str, params: &Value) -> Option<Value> {
    let offer = OFFER.with(|o| o.borrow_mut().take())?;
    if offer.command != command || offer.params != *params {
        return None;
    }
    // The command starts from the design the offer was made on, but for the id counter an edit
    // may have raised.
    if !Arc::ptr_eq(&offer.base, &s.doc) {
        let mut base = (*offer.base).clone();
        base.next_id = s.doc.next_id;
        if base != *s.doc {
            return None;
        }
    }
    let known: Vec<u64> = s.doc.assembly.joints.iter().map(|j| j.id).chain(s.visibility.hidden_joints.iter().copied()).collect();
    s.visibility.hidden_joints.extend(offer.hidden_joints.iter().filter(|j| !known.contains(j)));
    let mut doc = offer.doc;
    doc.next_id = doc.next_id.max(s.doc.next_id);
    s.doc = Arc::new(doc);
    // A shared answer about the design before it is forgotten; the design has one owner here, so
    // nothing is copied.
    let _ = s.doc_mut();
    Some(offer.reply)
}
