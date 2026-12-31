// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid desktop app: a thin shell around SolidCraft's `SolveApp`.
//!
//! Usage: `triya [--control <port>] [--sample] [design.sc | part.step]…`
//!
//! What it adds to upstream's engine and UI: the `vessel.*` commands ([`triya_ui::register`]),
//! the Triya title, window icon and app id, the Vessel panel and Triya's About window drawn around
//! `SolveApp::ui`, and no update check (`Services::http_get = None`: upstream's checker would offer
//! SolidCraft releases). It is **not** a copy of upstream's 2,700-line `apps/solidcraft`: the
//! Windows native crash filter and resize border, macOS Finder open events, Space Mouse, the
//! startup safe-mode counter, the agent chat's API agents and keychain stay upstream's and are
//! left out of the beta (PLAN T1.3, PROGRESS.md "Decisions"). Panics and unclean exits still
//! leave crash reports (`solidcraft_engine::crash`).
//!
//! `--control <port>` (or `SOLIDCRAFT_CONTROL_PORT`) starts upstream's localhost JSON-lines
//! control server (`apps/solidcraft/src/control_server.rs`, compiled here unchanged); see
//! docs/control-protocol.md.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

#[allow(dead_code)] // `Wake::set` is for upstream's own window runner; this shell runs on eframe
#[path = "../../../../apps/solidcraft/src/control_server.rs"]
mod control_server;

use solidcraft_engine::{Session, io};
use solidcraft_ui_egui::{OpenFilter, Services, SolveApp};
use std::io::Write;

const DEPTH_BITS: u8 = 24;
/// The section cap marks where it shows in the stencil.
const STENCIL_BITS: u8 = 8;
const MSAA: u16 = 4;
/// Window icon size (pixels), drawn by `triya_brand::mark`.
const ICON_SIZE: u32 = 64;

struct App {
    solve: SolveApp,
    vessel: triya_ui::VesselPanel,
    about: triya_ui::about::About,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.solve.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            solidcraft_ui_egui::documents::request_quit(&mut self.solve);
        }
        self.solve.logic(ctx);
        if self.solve.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // First: a nozzle table pasted on the Schedule page is the panel's, not the design's.
        self.vessel.raw_input_hook(&self.solve, ctx, raw);
        self.solve.raw_input_hook(raw);
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Triya's About replaces upstream's (Help ▸ About): a request from the last frame is taken
        // before the app draws, one made while it draws right after.
        self.about.intercept(&mut self.solve);
        self.solve.ui(ui);
        let ctx = ui.ctx().clone();
        self.vessel.show(&mut self.solve, &ctx);
        self.about.show(&mut self.solve, &ctx);
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(solidcraft_ui_egui::prefs::STORAGE_KEY, self.solve.prefs());
    }
    fn on_exit(&mut self) {
        solidcraft_ui_egui::agent_chat::shutdown(&mut self.solve);
        solidcraft_ui_egui::recovery_ui::close(&mut self.solve);
        solidcraft_engine::crash::end_session();
    }
}

/// The patterns a file dialog lists `ext` by, with a Creo file's versions (`plate.prt.3`). The macOS
/// dialog takes extensions, not patterns, and goes by a name's last one.
fn dialog_patterns(ext: &str) -> Vec<String> {
    if cfg!(target_os = "macos") { io::dialog_last_extensions(ext) } else { io::dialog_patterns(ext) }
}

/// Each extension in lower and upper case (Linux dialogs match case), as upstream's shell does.
fn case_variants(exts: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for e in exts {
        for v in dialog_patterns(e).iter().flat_map(|p| [p.to_ascii_lowercase(), p.to_ascii_uppercase()]) {
            if !all.contains(&v) {
                all.push(v);
            }
        }
    }
    all
}

/// Upstream's name for a design file type ("SolidCraft Part") under Triya's product name.
fn product_label(label: &str) -> String {
    label.replace(triya_brand::UPSTREAM_NAME, triya_brand::APP_NAME)
}

/// The open dialog's filters, as upstream's shell: the command's groups first (one without a label
/// is named after its extensions), then the format registry's groups, then everything.
fn with_open_filters(mut dialog: rfd::AsyncFileDialog, filters: &[OpenFilter]) -> rfd::AsyncFileDialog {
    for filter in filters {
        let extensions: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
        let label =
            if filter.label.is_empty() { extensions.iter().map(|e| e.to_uppercase()).collect::<Vec<_>>().join(", ") } else { filter.label.clone() };
        dialog = dialog.add_filter(label, &case_variants(&extensions));
    }
    dialog = dialog.add_filter("Designs, CAD files and meshes", &case_variants(&io::formats::open_extensions(true)));
    for (label, exts) in io::formats::import_filters(true) {
        dialog = dialog.add_filter(label, &case_variants(&exts));
    }
    dialog.add_filter("All files", &["*"])
}

fn services(cc: &eframe::CreationContext<'_>) -> Services {
    let parent = rfd::AsyncFileDialog::new().set_parent(cc);
    let open_parent = parent.clone();
    let many_parent = parent.clone();
    Services {
        pick_open: Some(Box::new(move |filters: &[OpenFilter]| {
            let future = with_open_filters(open_parent.clone(), filters).pick_file();
            Box::pin(async move { future.await.map(|p| p.path().to_string_lossy().into_owned()) })
        })),
        // Insert Mesh: the same dialog, with several files allowed.
        pick_open_many: Some(Box::new(move |filters: &[OpenFilter]| {
            let future = with_open_filters(many_parent.clone(), filters).pick_files();
            Box::pin(async move { future.await.unwrap_or_default().iter().map(|p| p.path().to_string_lossy().into_owned()).collect() })
        })),
        pick_save: Some(Box::new(move |name: &str, exts: &[&str]| {
            let dialog = parent.clone().set_file_name(name);
            // A design's Save As offers each type a design is saved as, the name's own first.
            let dialog = if exts == io::formats::DESIGN_SAVE_EXTS {
                io::formats::design_save_filters(name)
                    .into_iter()
                    .fold(dialog, |dialog, (label, ext)| dialog.add_filter(product_label(label), &[ext]))
            } else if exts == [io::DRAWING_EXT] {
                dialog.add_filter(product_label(io::formats::design_type_label(io::DRAWING_EXT)), exts)
            } else {
                dialog.add_filter("File", exts)
            };
            let future = dialog.save_file();
            Box::pin(async move { future.await.map(|p| p.path().to_string_lossy().into_owned()) })
        })),
        // Upstream's update checker polls SolidCraft's releases: never for Triya.
        http_get: None,
        http_download: None,
        // Already an installed app: only the browser build offers to install.
        install_app: None,
        ..Default::default()
    }
}

/// The per-user settings folder (eframe's `app.ron`), separate from SolidCraft's. An install
/// from before the rename (ADR-0008) keeps its folder, so its preferences and recent files stay.
fn settings_dir() -> Option<std::path::PathBuf> {
    let current = eframe::storage_dir(triya_brand::APP_NAME)?;
    if current.exists() {
        return Some(current);
    }
    let legacy = triya_brand::LEGACY_APP_NAMES.iter().filter_map(|name| eframe::storage_dir(name)).find(|dir| dir.exists());
    Some(legacy.unwrap_or(current))
}

fn viewport() -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default()
        .with_title(triya_brand::APP_NAME)
        .with_inner_size([1600.0, 1000.0])
        .with_min_inner_size([960.0, 600.0])
        .with_drag_and_drop(true)
        .with_app_id(triya_brand::APP_ID);
    match triya_ui::icons::window_icon(ICON_SIZE) {
        Some(icon) => builder.with_icon(icon),
        None => builder,
    }
}

fn main() -> eframe::Result {
    let mut control_port: Option<u16> = solidcraft_engine::geom::env::var("CONTROL_PORT").and_then(|p| p.parse().ok());
    let mut files = Vec::new();
    let mut sample = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--control" => control_port = args.next().and_then(|p| p.parse().ok()),
            "--sample" => sample = true,
            "--version" | "-V" => {
                println!("triya {} (SolidCraft {})", triya_brand::VERSION, triya_brand::UPSTREAM_VERSION);
                return Ok(());
            }
            "--help" | "-h" => {
                println!("usage: triya [--control PORT] [--sample] [design.sc | part.step]…");
                return Ok(());
            }
            _ => files.push(a),
        }
    }
    // Commands first (SolidCraft's own families too, `triya_ui::register`): every session made from
    // here on knows `vessel.*`.
    if let Err(e) = triya_ui::register() {
        let _ = writeln!(std::io::stderr(), "{}: {e}", triya_brand::APP_NAME);
    }
    // Upstream's start sequence (apps/solidcraft, v0.78): the build stamp, the model
    // cache's key, the kernel's fix set, each design's own "Certify geometry" setting, the STEP
    // import store, the plugin compile cache, the message catalogs, the look's tables (icons, glyphs, built-in themes, before preferences are read),
    // the workspace tabs and the navigation slots.
    solidcraft_engine::io::set_source_commit(env!("SOLIDCRAFT_COMMIT"));
    solidcraft_engine::io::set_evaluation_source(env!("SOLIDCRAFT_EVALUATION_SOURCE"));
    solidcraft_ui_egui::help::set_build(env!("SOLIDCRAFT_SHORT_COMMIT"), env!("SOLIDCRAFT_BUILD_DATE"));
    solidcraft_engine::kernel::start();
    solidcraft_engine::kernel::rigor::follow_designs();
    solidcraft_engine::use_step_import_store();
    solidcraft_engine::plugin::configure_compile_cache();
    solidcraft_ui_egui::i18n::install();
    solidcraft_look::install_tables();
    solidcraft_ui_egui::workspace::install_tabs();
    solidcraft_ui_egui::navigation_slots::install();
    let crashed = solidcraft_engine::crash::default_dir()
        .map(|dir| {
            let build = solidcraft_engine::crash::Build {
                version: solidcraft_ui_egui::help::VERSION,
                commit: solidcraft_ui_egui::help::commit(),
                built: solidcraft_ui_egui::help::build_date(),
            };
            solidcraft_engine::crash::install(dir, build)
        })
        .unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: viewport(),
        depth_buffer: DEPTH_BITS,
        stencil_buffer: STENCIL_BITS,
        multisampling: MSAA,
        persistence_path: settings_dir().map(|d| d.join("app.ron")),
        ..Default::default()
    };
    let result = eframe::run_native(
        triya_brand::APP_NAME,
        options,
        Box::new(move |cc| {
            // As upstream (v0.55): logic-only passes between frames never replay stale input.
            solidcraft_ui_egui::install_logic_input_guard(&cc.egui_ctx);
            solidcraft_ui_egui::fonts::setup_fonts(&cc.egui_ctx);
            let mut app = SolveApp::new(Session::default(), services(cc));
            app.apply_off_thread = Some(solidcraft_ui_egui::dialogs::APPLY_AT_ONCE);
            // The OS title bar shows "Triya Solid"; upstream's custom bar is SolidCraft's chrome.
            app.custom_titlebar = false;
            // A new install starts on Triya's light theme; saved preferences load unchanged.
            triya_ui::load_prefs_or_defaults(&mut app, cc.storage.and_then(|s| solidcraft_ui_egui::prefs::stored(|k| s.get_string(k))));
            app.msaa_at_setup = Some(app.preferences.msaa);
            if let Some(rs) = &cc.wgpu_render_state {
                solidcraft_ui_egui::gpu::expect_look(&app.preferences);
                app.set_wgpu(rs, DEPTH_BITS, STENCIL_BITS, u32::from(MSAA));
                solidcraft_ui_egui::gpu::install_picture_renderer(rs);
            }
            // `--control`/the environment name a port for this run; otherwise upstream's preference
            // opens its port, and turning it off or on later takes effect at once
            // (docs/control-protocol.md).
            // No waker of its own: a request asks for a repaint, and eframe runs the logic pass by
            // itself when a covered window gets no frame (250 ms).
            let wake = control_server::Wake::default();
            let ctx = cc.egui_ctx.clone();
            let control_wake = wake.clone();
            solidcraft_ui_egui::control_switch::launch(
                &mut app,
                Box::new(move |listen| control_server::start(listen, ctx.clone(), control_wake.clone())),
                control_port,
            );
            // The agent chat's MCP bridge reaches the app through an endpoint of its own.
            let ctx = cc.egui_ctx.clone();
            app.agent_chat.control_starter = Some(Box::new(move |tx| control_server::listen_agent(tx, ctx.clone(), &wake)));
            if sample {
                if let Err(e) = app.session.run_script(&solidcraft_engine::sample::script()) {
                    app.set_status(format!("sample: {e}"), true);
                }
                app.session.doc_mut().name = "Sample Plate".into();
                app.session.mark_saved();
                app.session.undo.clear();
            }
            for f in &files {
                app.open_path_async(f);
            }
            if files.is_empty() && !sample {
                solidcraft_ui_egui::prefs::apply_new_design(&mut app);
            }
            if files.is_empty() && !sample && control_port.is_none() {
                let rev = app.session.revision;
                app.home.show(rev);
            }
            if let Some(dir) = solidcraft_engine::recovery::default_dir() {
                let every = if app.autosave_minutes > 0.0 { app.autosave_minutes * 60.0 } else { f64::MAX / 4.0 };
                solidcraft_ui_egui::recovery_ui::start(&mut app, &dir, std::time::Duration::from_secs_f64(every.min(1e9)));
            }
            solidcraft_ui_egui::crash_ui::announce(&mut app, &crashed);
            Ok(Box::new(App { solve: app, vessel: triya_ui::VesselPanel::default(), about: triya_ui::about::About::default() }))
        }),
    );
    control_server::remove_token_file();
    result
}
