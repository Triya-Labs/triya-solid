// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A compute worker of its own for vessel regenerations (`triya_vessel::ahead`,
//! `triya_ui::vessel::regen`): the page sends the design, goes on drawing and shows the stages the
//! worker reports, and takes the finished vessel in when it comes. Not the history worker's: a
//! long regeneration would hold up an undo, and this one keeps its vessel's evaluation from one
//! regeneration to the next.
use std::cell::RefCell;

use triya_ui::vessel::regen::{Answer, Background};
use triya_web::{Kind, frame, read, read_stage};

use crate::form_check_worker::Port;

/// Longest the page waits for a worker to start, and for one to say anything while it builds.
const START_MS: f64 = 2.0 * 60_000.0;
const SILENT_MS: f64 = 10.0 * 60_000.0;

struct Job {
    id: u64,
    /// Until the worker is ready to take it.
    request: Option<Vec<u8>>,
    deadline: f64,
}

#[derive(Default)]
struct State {
    port: Option<Port>,
    ready: bool,
    job: Option<Job>,
    last_id: u64,
}

pub(crate) struct VesselWorker {
    state: RefCell<State>,
    ctx: egui::Context,
}

impl VesselWorker {
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        Self { state: RefCell::default(), ctx: ctx.clone() }
    }
}

impl State {
    /// Forget the worker (dropping its port ends it).
    fn reset(&mut self) {
        self.port = None;
        self.ready = false;
        self.job = None;
    }

    fn progress(&mut self) -> Result<Option<Answer>, String> {
        let clock = solidcraft_ui_egui::now_ms();
        let port = self.port.as_ref().ok_or("disconnected")?;
        if let Some(message) = port.receive() {
            let message = message?;
            let (kind, id, payload) = read(&message)?;
            if kind == Kind::Ready && !self.ready {
                self.ready = true;
            } else {
                let job = self.job.as_mut().filter(|job| self.ready && job.request.is_none()).ok_or("a message to no request")?;
                match kind {
                    Kind::Stage if id == job.id => {
                        let (done, total, label) = read_stage(payload)?;
                        triya_vessel::commands::progress::show(done, total, label);
                        job.deadline = clock + SILENT_MS;
                    }
                    Kind::Vesseled if id == job.id => {
                        self.job = None;
                        return Ok(Some(Answer::Done(payload.to_vec())));
                    }
                    Kind::Refused if id == job.id => {
                        self.job = None;
                        return Ok(Some(Answer::Refused(String::from_utf8_lossy(payload).into_owned())));
                    }
                    _ => return Err("an unexpected message".into()),
                }
            }
        }
        let Some(job) = self.job.as_mut() else { return Ok(None) };
        if clock >= job.deadline {
            return Err("timed out".into());
        }
        if self.ready
            && let Some(request) = job.request.take()
        {
            if !port.post(&request) {
                return Err("could not be sent the design".into());
            }
            job.deadline = clock + SILENT_MS;
        }
        Ok(None)
    }
}

impl Background for VesselWorker {
    fn start(&self, request: Vec<u8>) -> bool {
        let mut state = self.state.borrow_mut();
        if state.job.is_some() {
            return false;
        }
        let Some(id) = state.last_id.checked_add(1) else { return false };
        let Ok(request) = frame(Kind::Vessel, id, &request) else { return false };
        if state.port.is_none() {
            match Port::open(&self.ctx) {
                Ok(port) => state.port = Some(port),
                Err(error) => {
                    log::warn!("vessel worker: {error}");
                    return false;
                }
            }
        }
        state.last_id = id;
        state.job = Some(Job { id, request: Some(request), deadline: solidcraft_ui_egui::now_ms() + START_MS });
        self.ctx.request_repaint();
        true
    }

    fn poll(&self) -> Option<Answer> {
        let mut state = self.state.borrow_mut();
        match state.progress() {
            Ok(answer) => answer,
            Err(error) => {
                state.reset();
                Some(Answer::Lost(error))
            }
        }
    }

    fn stop(&self) {
        self.state.borrow_mut().reset();
    }
}
