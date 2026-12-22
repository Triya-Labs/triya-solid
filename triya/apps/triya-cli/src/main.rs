// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid headless command line: upstream's `solidcraft-cli` (every subcommand: `run`,
//! `eval`, `snapshot`, `commands`, `mcp`, …) with the overlay's `vessel.*` commands registered
//! before the first `Session`, and the stdio MCP server reporting `serverInfo.name = "triya-solid"`
//! ([`triya_mcp`]). Since SolidCraft v0.53 the CLI is a library (`solidcraft_cli::run`), so this
//! binary calls it instead of compiling a copy of its source.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::io::Write;
use std::process::ExitCode;

mod triya_mcp;

fn main() -> ExitCode {
    solidcraft_engine_app::install();
    for commands in [triya_vessel::COMMANDS, triya_ga::COMMANDS] {
        if let Err(e) = solidcraft_engine::cmd::triya_extra::register(commands) {
            let _ = writeln!(std::io::stderr(), "triya-cli: {e}");
            return ExitCode::FAILURE;
        }
    }
    // Plan-2 E1: the exchanger's hooks into the vessel engine and its `hx.*` commands.
    if let Err(e) = triya_hx::register() {
        let _ = writeln!(std::io::stderr(), "triya-cli: {e}");
        return ExitCode::FAILURE;
    }
    // Weld beads at the vessel's joints in pictures (`view.snapshot`), as the apps draw them.
    triya_vessel::welds::register();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if triya_mcp::relays(&args) {
        return triya_mcp::relay();
    }
    solidcraft_cli::run()
}
