// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Regenerate without freezing the window, and by itself after each change (Plan-2 T6).
//!
//! Desktop: `vessel.regenerate` (incremental since Phase B: only the parts whose inputs changed)
//! runs on a scratch copy of the session on a worker thread, shows
//! `triya_vessel::commands::progress` as a bar, and hands the result back with
//! `Session::accept_computed`. A change made meanwhile asks the running job to stop
//! (`triya_vessel::regen::cancel`) and its result is dropped; the next one starts after a short
//! pause.
//!
//! An automatic regeneration that follows the workspace's own edit directly is folded into that
//! edit's undo step, so one Ctrl+Z takes back the change and its solid together.
//!
//! Browser: wasm has no threads, and upstream 0.53's compute worker can't hand evaluated bodies
//! back to the page (no API transfers an evaluated model between sessions), so the command runs on
//! the window thread, one frame after the bar is drawn, after a longer pause (the analytic strip,
//! wheel and ghosts update at once meanwhile). See PROGRESS.md "Decisions" (Plan-2 C).

use serde_json::{Value, json};
use solidcraft_ui_egui::SolveApp;

#[cfg(not(target_arch = "wasm32"))]
type Outcome = Result<(solidcraft_engine::Session, Value), String>;

/// How long the model rests after a change before it regenerates by itself (ms).
#[cfg(not(target_arch = "wasm32"))]
pub const SETTLE_MS: f64 = 350.0;
#[cfg(target_arch = "wasm32")]
pub const SETTLE_MS: f64 = 1200.0;

#[cfg(not(target_arch = "wasm32"))]
struct Job {
    revision: u64,
    rx: std::sync::mpsc::Receiver<Outcome>,
    thread: std::thread::ThreadId,
}

/// A regeneration in flight, and whether one is owed.
#[derive(Default)]
pub struct Regen {
    #[cfg(not(target_arch = "wasm32"))]
    job: Option<Job>,
    /// Browser: frames left before the command runs.
    #[cfg(target_arch = "wasm32")]
    countdown: Option<u8>,
    #[cfg(target_arch = "wasm32")]
    params: Value,
    started: f64,
    /// Fold the result into the edit it follows.
    merge: bool,
    /// The running one started by itself.
    pub auto: bool,
    /// How long the last one took (s).
    pub last_s: f64,
    /// The model changed since the last regeneration started.
    pub stale: bool,
    /// When the workspace last changed the model (ms) and the design revision that change left.
    changed_at: f64,
    changed_rev: Option<u64>,
}

/// What a finished regeneration reports to the workspace.
pub enum Finished {
    Done(Value),
    Failed(String),
}

impl Regen {
    /// A regeneration is running.
    pub fn busy(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.job.is_some();
        #[cfg(target_arch = "wasm32")]
        return self.countdown.is_some();
    }

    /// The window can't take edits now (the browser runs it on the window thread).
    pub fn blocking(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return false;
        #[cfg(target_arch = "wasm32")]
        return self.busy();
    }

    /// The workspace changed the model: one is owed; a running one is out of date.
    pub fn model_changed(&mut self, app: &SolveApp) {
        self.stale = true;
        self.changed_at = solidcraft_ui_egui::now_ms();
        self.changed_rev = Some(app.session.revision);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(j) = &self.job {
            triya_vessel::regen::cancel::request(j.thread);
        }
    }

    /// An automatic one is due: owed, nothing running, the model has rested and the person is
    /// not in the middle of something (see [`held`]).
    pub fn due(&self, app: &SolveApp, ctx: &egui::Context) -> bool {
        self.stale && !self.busy() && solidcraft_ui_egui::now_ms() - self.changed_at >= SETTLE_MS && app.session.active_sketch.is_none() && !held(ctx)
    }

    /// Start a regeneration (nothing when one is running); `join`: `join_nozzles`; `full`:
    /// rebuild every part; `auto`: started by itself after an edit.
    pub fn start(&mut self, app: &mut SolveApp, join: bool, full: bool, auto: bool) {
        if self.busy() {
            return;
        }
        self.started = solidcraft_ui_egui::now_ms();
        self.stale = false;
        self.auto = auto;
        // Fold into the edit only when nothing else changed the design since.
        self.merge = auto && self.changed_rev == Some(app.session.revision);
        let mut params = json!({"join_nozzles": join});
        if full {
            params["full"] = json!(true);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut scratch = app.session.scratch();
            let (tx, rx) = std::sync::mpsc::channel();
            let fallback = params.clone();
            let spawned = std::thread::Builder::new().name("vessel-regenerate".into()).spawn(move || {
                let r = scratch.execute("vessel.regenerate", &params).map(|v| (scratch, v)).map_err(|e| e.to_string());
                let _ = tx.send(r);
            });
            match spawned {
                Ok(h) => self.job = Some(Job { revision: app.session.revision, rx, thread: h.thread().id() }),
                // No thread to be had: run it here.
                Err(_) => {
                    let _ = app.run("vessel.regenerate", fallback);
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = app;
            self.params = params;
            self.countdown = Some(2);
        }
    }

    /// Seconds since the regeneration started.
    pub fn elapsed_s(&self) -> f64 {
        (solidcraft_ui_egui::now_ms() - self.started) / 1000.0
    }

    /// Call once a frame: takes in a finished regeneration.
    pub fn poll(&mut self, app: &mut SolveApp, ctx: &egui::Context) -> Option<Finished> {
        if self.stale {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !self.busy() {
            return None;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let job = self.job.as_ref()?;
            let outcome = match job.rx.try_recv() {
                Ok(o) => o,
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("the regeneration stopped unexpectedly".into()),
            };
            let rev = job.revision;
            self.job = None;
            self.last_s = self.elapsed_s();
            Some(match outcome {
                Ok((computed, reply)) if app.session.revision == rev => {
                    let steps = app.session.undo.len();
                    match app.session.accept_computed(computed) {
                        Ok(()) => {
                            self.fold(app, steps);
                            Finished::Done(reply)
                        }
                        Err(e) => Finished::Failed(format!("the regenerated vessel could not be installed: {e}")),
                    }
                }
                // Changed meanwhile: the next one is already owed.
                Ok(_) if self.stale => return None,
                Ok(_) => Finished::Failed("the design changed while the vessel regenerated; Regenerate again".into()),
                Err(_) if self.stale => return None,
                Err(e) => Finished::Failed(e),
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            match self.countdown {
                // An automatic one waits while the person is mid-click or typing.
                Some(0) if self.auto && held(ctx) => None,
                Some(0) => {
                    self.countdown = None;
                    let steps = app.session.undo.len();
                    let r = app.run("vessel.regenerate", self.params.clone());
                    self.last_s = self.elapsed_s();
                    Some(match r {
                        Ok(v) => {
                            self.fold(app, steps);
                            Finished::Done(v)
                        }
                        Err(e) => Finished::Failed(e),
                    })
                }
                Some(n) => {
                    self.countdown = Some(n - 1);
                    None
                }
                None => None,
            }
        }
    }

    /// An automatic regeneration right after the workspace's edit becomes part of that edit's
    /// undo step: the step it added is dropped, so undoing the edit restores the design (and its
    /// bodies) from before the edit.
    fn fold(&mut self, app: &mut SolveApp, steps_before: usize) {
        if self.merge && steps_before > 0 && app.session.undo.len() == steps_before + 1 {
            app.session.undo.pop();
        }
        self.merge = false;
        self.changed_rev = None;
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
        ui.add(egui::ProgressBar::new(fraction).text(text).desired_width(220.0).animate(true));
    }
}

/// Whether an automatic regeneration should wait: a pointer button is held or a field has the
/// keyboard. In the browser a regeneration runs on the window thread, and one that starts
/// between a press and its release turns the click into a long press (a field clicked just
/// after a quick add never got the keyboard); a field being typed in commits when it is left,
/// which owes a new regeneration anyway.
pub fn held(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.any_down()) || ctx.text_edit_focused()
}
