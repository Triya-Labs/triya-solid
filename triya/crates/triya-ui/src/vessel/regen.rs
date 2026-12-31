// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Regenerate without freezing the window, and by itself after each change (Plan-2 T6).
//!
//! Desktop: `vessel.regenerate` (incremental since Phase B: only the parts whose inputs changed)
//! runs on a scratch copy of the session on a worker thread, shows
//! `triya_vessel::commands::progress` as a bar, and hands the result back with
//! `Session::accept_computed`. A change made meanwhile asks the running job to stop
//! (`triya_vessel::regen::cancel`) and its result is dropped; the next one starts after a short
//! pause.
//!
//! Browser: wasm has no threads, so the command runs in the web app's own worker
//! ([`Background`], `triya_vessel::ahead`): the page sends the design as bytes, goes on drawing,
//! and takes the finished design in when it comes back. The worker can't be interrupted without
//! losing what it has built, so a change to the vessel meanwhile does not stop it: the result is
//! taken in under the edited vessel, and the next regeneration builds the edited parts only. Any
//! other change to the design (an undo, a sketch) ends the worker's job. Only when no worker can be
//! had does the command run on the window thread, one frame after the bar is drawn.
//!
//! An automatic regeneration that follows the workspace's own edit directly is folded into that
//! edit's undo step, so one Ctrl+Z takes back the change and its solid together.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use solidcraft_engine::doc::Document;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::ahead::{self, Computed};

const REGENERATE: &str = "vessel.regenerate";

#[cfg(not(target_arch = "wasm32"))]
type Outcome = Result<(solidcraft_engine::Session, Value), String>;

/// How long the model rests after a change before it regenerates by itself (ms).
pub const SETTLE_MS: f64 = 350.0;
/// The same where the regeneration holds the window (a browser without the worker).
pub const SETTLE_HERE_MS: f64 = 1200.0;
/// A frame spends as long making the new bodies' pictures, before the finished design is taken in,
/// as the window needs to draw one, within these (ms): on a fast computer the view stays smooth,
/// on a slow one the pictures don't wait for dozens of slow frames. One body that takes longer
/// still gets its frame.
const WARM_MS: std::ops::RangeInclusive<f64> = 12.0..=100.0;
/// How often the window draws while the worker builds, for the elapsed time (ms). What the worker
/// sends wakes it at once; drawing without a pause would take the processor from the worker.
const WAIT_MS: u64 = 500;

/// A worker beside the window that runs vessel commands (`triya_vessel::ahead::Worker`), for a
/// shell without threads: the web app's.
pub trait Background {
    /// Take a request (`triya_vessel::ahead::request`); false when no worker can be had.
    fn start(&self, request: Vec<u8>) -> bool;
    /// What became of it, once. The host asks for a repaint when there is something to poll.
    fn poll(&self) -> Option<Answer>;
    /// End the running job and forget the worker (its next request starts a new one).
    fn stop(&self);
}

/// How a [`Background`] job ended.
pub enum Answer {
    /// The reply, for `triya_vessel::ahead::read`.
    Done(Vec<u8>),
    /// The command failed, with its message.
    Refused(String),
    /// The worker stopped or sent something else: nothing is known about the command.
    Lost(String),
}

#[cfg(not(target_arch = "wasm32"))]
struct Job {
    /// The session (a design tab's) and its revision when the job started.
    session: u64,
    revision: u64,
    rx: std::sync::mpsc::Receiver<Outcome>,
    thread: std::thread::ThreadId,
}

/// A regeneration in the shell's worker.
struct Away {
    host: Rc<dyn Background>,
    /// The session (a design tab's) and the design it was sent, and the session's revision when
    /// its design was last compared with that.
    session: u64,
    base: Arc<Document>,
    revision: u64,
    params: Value,
    /// What came back, while its pictures are made.
    done: Option<Computed>,
    /// When the last frame that made pictures ended (ms).
    warmed_at: Option<f64>,
    /// When the app first refused to take it in (ms).
    refused_at: Option<f64>,
}

enum Running {
    #[cfg(not(target_arch = "wasm32"))]
    Thread(Job),
    Away(Box<Away>),
    /// On the window thread, in this many frames.
    Here(u8, Value),
}

/// A regeneration in flight, and whether one is owed.
#[derive(Default)]
pub struct Regen {
    running: Option<Running>,
    host: Option<Rc<dyn Background>>,
    /// The design as the worker's last result left it: the worker knows its model.
    known: Option<Arc<Document>>,
    /// The designs whose solids are their models', as the undo steps hold them (newest last).
    clean: Vec<std::sync::Weak<Document>>,
    started: f64,
    /// Fold the result into the edit it follows.
    merge: bool,
    /// The running one started by itself.
    pub auto: bool,
    /// How long the last one took (s).
    pub last_s: f64,
    /// The model changed since the last regeneration started.
    pub stale: bool,
    /// The last one ended in an error: the solid is not the model's.
    pub failed: bool,
    /// When the workspace last changed the model (ms) and the design revision that change left.
    changed_at: f64,
    changed_rev: Option<u64>,
}

/// What a finished regeneration reports to the workspace.
pub enum Finished {
    Done(Value),
    Failed(String),
    /// Ended because the design changed under it.
    Stopped,
}

impl Regen {
    /// Run regenerations in `host` from now on, instead of on a thread or the window's.
    pub fn set_background(&mut self, host: Rc<dyn Background>) {
        self.host = Some(host);
    }

    /// A regeneration is running.
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The window can't take edits now (a regeneration is about to run on the window thread).
    pub fn blocking(&self) -> bool {
        matches!(self.running, Some(Running::Here(..)))
    }

    fn settle_ms(&self) -> f64 {
        if cfg!(target_arch = "wasm32") && self.host.is_none() { SETTLE_HERE_MS } else { SETTLE_MS }
    }

    /// The workspace changed the model: one is owed; a running one is out of date.
    pub fn model_changed(&mut self, app: &SolveApp) {
        self.stale = true;
        self.changed_at = solidcraft_ui_egui::now_ms();
        self.changed_rev = Some(app.session.revision);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(Running::Thread(j)) = &self.running {
            triya_vessel::regen::cancel::request(j.thread);
        }
    }

    /// The design was changed by something other than the workspace. An undo back to a design whose
    /// solid was built takes the owed regeneration back with the edit: run anyway, it changed
    /// nothing, and left one more undo step to press Ctrl+Z for (and nothing to redo).
    pub fn design_changed(&mut self, app: &SolveApp) {
        if self.stale && self.changed_rev != Some(app.session.revision) && self.is_clean(&app.session.doc) {
            self.stale = false;
            self.changed_rev = None;
        }
    }

    fn is_clean(&self, doc: &Arc<Document>) -> bool {
        self.clean.iter().filter_map(std::sync::Weak::upgrade).any(|c| Arc::ptr_eq(&c, doc) || *c == **doc)
    }

    /// An automatic one is due: owed, nothing running, the model has rested and the person is
    /// not in the middle of something (see [`held`]).
    pub fn due(&self, app: &SolveApp, ctx: &egui::Context) -> bool {
        self.stale
            && !self.busy()
            && solidcraft_ui_egui::now_ms() - self.changed_at >= self.settle_ms()
            && app.session.active_sketch.is_none()
            && !held(ctx)
    }

    /// Start a regeneration (nothing when one is running); `join`: `join_nozzles`; `full`:
    /// rebuild every part; `auto`: started by itself after an edit.
    pub fn start(&mut self, app: &mut SolveApp, join: bool, full: bool, auto: bool) {
        if self.busy() {
            return;
        }
        self.started = solidcraft_ui_egui::now_ms();
        self.stale = false;
        self.failed = false;
        self.auto = auto;
        // Fold into the edit only when nothing else changed the design since.
        self.merge = auto && self.changed_rev == Some(app.session.revision);
        let mut params = json!({"join_nozzles": join});
        if full {
            params["full"] = json!(true);
        }
        triya_vessel::commands::progress::show(0, 0, "");
        self.running = Some(match self.send(app, &params) {
            Some(away) => Running::Away(Box::new(away)),
            None => run_beside(app, params),
        });
    }

    /// Hand the regeneration to the shell's worker, when there is one that takes it.
    fn send(&self, app: &SolveApp, params: &Value) -> Option<Away> {
        let host = self.host.clone()?;
        let s = &app.session;
        // A worker that did not make this design is sent its model, or it would build all of it.
        let known = self.known.as_ref().is_some_and(|k| Arc::ptr_eq(k, &s.doc) || ahead::same_but_for_vessel(k, &s.doc));
        let request = match ahead::request(s, REGENERATE, params, !known && !s.doc.features.is_empty()) {
            Ok(request) => request,
            Err(e) => {
                solidcraft_engine::note!("{e}; the window regenerates itself");
                return None;
            }
        };
        let taken = host.start(request);
        taken.then(|| Away {
            host,
            session: s.uid,
            base: s.doc.clone(),
            revision: s.revision,
            params: params.clone(),
            done: None,
            warmed_at: None,
            refused_at: None,
        })
    }

    /// Seconds since the regeneration started.
    pub fn elapsed_s(&self) -> f64 {
        (solidcraft_ui_egui::now_ms() - self.started) / 1000.0
    }

    /// Call once a frame: takes in a finished regeneration.
    pub fn poll(&mut self, app: &mut SolveApp, ctx: &egui::Context) -> Option<Finished> {
        if self.stale && !self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let running = self.running.take()?;
        let wait = if matches!(running, Running::Away(_)) { WAIT_MS } else { 100 };
        ctx.request_repaint_after(std::time::Duration::from_millis(wait));
        let finished = match running {
            #[cfg(not(target_arch = "wasm32"))]
            Running::Thread(job) => self.poll_thread(app, job),
            Running::Away(away) => self.poll_away(app, ctx, away),
            Running::Here(frames, params) => self.poll_here(app, ctx, frames, params),
        };
        if self.running.is_none() {
            self.last_s = self.elapsed_s();
        }
        self.failed |= matches!(finished, Some(Finished::Failed(_)));
        if !self.stale && matches!(finished, Some(Finished::Done(_))) {
            self.clean.retain(|d| d.strong_count() > 0);
            self.clean.push(Arc::downgrade(&app.session.doc));
        }
        finished
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_thread(&mut self, app: &mut SolveApp, job: Job) -> Option<Finished> {
        let outcome = match job.rx.try_recv() {
            Ok(o) => o,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.running = Some(Running::Thread(job));
                return None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("the regeneration stopped unexpectedly".into()),
        };
        match outcome {
            Ok((computed, reply)) if (app.session.uid, app.session.revision) == (job.session, job.revision) => {
                let steps = app.session.undo.len();
                match app.session.accept_computed(computed) {
                    Ok(()) => {
                        self.fold(app, steps);
                        Some(Finished::Done(reply))
                    }
                    Err(e) => Some(Finished::Failed(format!("the regenerated vessel could not be installed: {e}"))),
                }
            }
            // Changed meanwhile: the next one is already owed.
            _ if self.stale => None,
            _ if app.session.uid == job.session && self.is_clean(&app.session.doc) => Some(Finished::Stopped),
            Ok(_) => Some(Finished::Failed("the design changed while the vessel regenerated; Regenerate again".into())),
            Err(e) => Some(Finished::Failed(e)),
        }
    }

    fn poll_away(&mut self, app: &mut SolveApp, ctx: &egui::Context, mut away: Box<Away>) -> Option<Finished> {
        let same_tab = app.session.uid == away.session;
        if !same_tab || app.session.revision != away.revision {
            away.revision = app.session.revision;
            // An edit of the vessel (the workspace's, or a command's from the ribbon) is brought in
            // with the result; after an undo or any other change the result is another design's.
            let changed = !same_tab || *away.base != *app.session.doc;
            let own = self.stale && self.changed_rev == Some(app.session.revision);
            let kept = same_tab && (own || app.session.redo.is_empty()) && ahead::same_but_for_vessel(&away.base, &app.session.doc);
            if changed && kept && !own {
                self.model_changed(app);
            }
            if changed && !kept {
                self.known = None;
                if away.done.is_none() {
                    away.host.stop();
                }
                return (!self.stale).then_some(Finished::Stopped);
            }
        }
        let Some(done) = &mut away.done else {
            match away.host.poll() {
                None => {}
                Some(Answer::Done(bytes)) => match ahead::read(&bytes) {
                    // Its pictures from the next frame on: reading it took this one's time.
                    Ok(done) => {
                        away.done = Some(done);
                        ctx.request_repaint();
                    }
                    Err(e) => return self.lost(&e.to_string(), away.params),
                },
                Some(Answer::Refused(e)) => {
                    self.known = None;
                    return (!self.stale).then_some(Finished::Failed(e));
                }
                Some(Answer::Lost(e)) => return self.lost(&e, away.params),
            }
            self.running = Some(Running::Away(away));
            return None;
        };
        let frame = solidcraft_ui_egui::now_ms();
        let budget = away.warmed_at.map_or(0.0, |ended| frame - ended).clamp(*WARM_MS.start(), *WARM_MS.end());
        let quality = solidcraft_engine::doc::display_quality::current();
        let mut more = true;
        while more && solidcraft_ui_egui::now_ms() - frame < budget {
            more = done.warm(quality);
        }
        away.warmed_at = Some(solidcraft_ui_egui::now_ms());
        let (made, all) = done.warmed();
        triya_vessel::commands::progress::show(made, all, "display");
        // Taking the design in redraws everything: not in the middle of a drag, an orbit or a sketch.
        if more || app.session.active_sketch.is_some() || ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint();
            self.running = Some(Running::Away(away));
            return None;
        }
        let edited = *away.base != *app.session.doc;
        if edited {
            if let Err(e) = done.rebase(&app.session) {
                self.known = None;
                return Some(Finished::Failed(format!("the finished vessel does not fit the edited one: {e}")));
            }
            // The step it joins is the newest edit's.
            self.merge = self.auto;
        }
        let steps = app.session.undo.len();
        done.offer(&mut app.session, REGENERATE, &away.params);
        let r = app.run(REGENERATE, away.params.clone());
        let run = ahead::withdraw(&mut app.session);
        match r {
            Ok(v) => {
                let here = app.session.model.last_recomputed;
                if here > 0 {
                    solidcraft_engine::note!("the window evaluated {here} features of the finished vessel itself");
                }
                self.known = Some(app.session.doc.clone());
                let folded = self.fold(app, steps);
                if edited {
                    // The edit is still owed its solid, and that one joins the same step.
                    self.changed_rev = folded.then_some(app.session.revision);
                }
                Some(Finished::Done(v))
            }
            // The app runs no command now (it is saving a file): again shortly.
            Err(_) if !run && self.waits(&mut away) => {
                self.running = Some(Running::Away(away));
                None
            }
            Err(e) => {
                self.known = None;
                Some(Finished::Failed(e))
            }
        }
    }

    /// Whether to go on trying to take a finished vessel in, a minute at most.
    fn waits(&self, away: &mut Away) -> bool {
        let now = solidcraft_ui_egui::now_ms();
        now - *away.refused_at.get_or_insert(now) < 60_000.0
    }

    /// The worker is gone, with nothing known about the command: the window runs it itself.
    fn lost(&mut self, why: &str, params: Value) -> Option<Finished> {
        solidcraft_engine::note!("vessel worker: {why}; the window regenerates itself");
        self.known = None;
        // Owed again anyway after an edit: the next one starts a new worker.
        if !self.stale {
            self.running = Some(Running::Here(2, params));
        }
        None
    }

    fn poll_here(&mut self, app: &mut SolveApp, ctx: &egui::Context, frames: u8, params: Value) -> Option<Finished> {
        // The bar is drawn first; an automatic one waits while the person is mid-click or typing.
        if frames > 0 || (self.auto && held(ctx)) {
            self.running = Some(Running::Here(frames.saturating_sub(1), params));
            return None;
        }
        let steps = app.session.undo.len();
        Some(match app.run(REGENERATE, params) {
            Ok(v) => {
                self.fold(app, steps);
                Finished::Done(v)
            }
            Err(e) => Finished::Failed(e),
        })
    }

    /// An automatic regeneration right after the workspace's edit becomes part of that edit's
    /// undo step: the step it added is dropped, so undoing the edit restores the design (and its
    /// bodies) from before the edit. Whether it did.
    fn fold(&mut self, app: &mut SolveApp, steps_before: usize) -> bool {
        let fold = self.merge && steps_before > 0 && app.session.undo.len() == steps_before + 1;
        if fold {
            app.session.undo.pop();
        }
        self.merge = false;
        self.changed_rev = None;
        fold
    }

    /// The progress bar (while busy).
    pub fn show(&self, ui: &mut egui::Ui) {
        if !self.busy() {
            return;
        }
        let (done, total, label) = triya_vessel::commands::progress::get();
        let fraction = if total > 0 { done as f32 / total as f32 } else { 0.0 };
        let text = if total > 0 {
            format!("Regenerating: {label} ({done}/{total}) · {:.0} s", self.elapsed_s())
        } else {
            format!("Regenerating… {:.0} s", self.elapsed_s())
        };
        // (An animated bar draws the window without a pause: see `WAIT_MS`.)
        let animate = !matches!(self.running, Some(Running::Away(_)));
        ui.add(egui::ProgressBar::new(fraction).text(text).desired_width(220.0).animate(animate));
    }
}

/// Whether an automatic regeneration should wait: a pointer button is held or a field has the
/// keyboard. One that runs on the window thread and starts between a press and its release turns
/// the click into a long press (a field clicked just after a quick add never got the keyboard);
/// a field being typed in commits when it is left, which owes a new regeneration anyway.
pub fn held(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.any_down()) || ctx.text_edit_focused()
}

/// Run it without the shell's worker: on a thread of its own, or where there are none (or none to
/// be had) on the window's, once the bar is drawn.
fn run_beside(app: &SolveApp, params: Value) -> Running {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut scratch = app.session.scratch();
        let (tx, rx) = std::sync::mpsc::channel();
        let given = params.clone();
        let spawned = std::thread::Builder::new().name("vessel-regenerate".into()).spawn(move || {
            let r = scratch.execute(REGENERATE, &given).map(|v| (scratch, v)).map_err(|e| e.to_string());
            let _ = tx.send(r);
        });
        if let Ok(h) = spawned {
            return Running::Thread(Job { session: app.session.uid, revision: app.session.revision, rx, thread: h.thread().id() });
        }
    }
    let _ = app;
    Running::Here(2, params)
}
