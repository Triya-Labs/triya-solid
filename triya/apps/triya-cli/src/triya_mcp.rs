// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The MCP server's stdout, with Triya CAD 3D's name in the `initialize` answer.
//!
//! Upstream's `Server` writes `serverInfo: {name: "solidcraft", title: "SolidCraft"}` from a
//! literal (`crates/mcp/src/server.rs`) and has no parameter for it, and since v0.53 the CLI
//! library writes the stdio server's answers straight to the process's stdout. So `triya-cli mcp`
//! (stdio) starts itself again as a child that runs upstream's server ([`CHILD_ENV`] set), and
//! copies the child's stdout through [`Renamed`]: every line passes unchanged except a JSON-RPC
//! response whose `result` carries `serverInfo`, which gets [`triya_brand::MCP_SERVER_NAME`],
//! [`triya_brand::APP_NAME`] and [`triya_brand::VERSION`]. stdin and stderr are inherited. No seam in
//! upstream's MCP crate. `mcp --http` and `mcp setup` run upstream's code unchanged.
//! Tested through the built binary (`tests/cli.rs`).

use std::io::{BufRead, Write};
use std::process::ExitCode;

/// Set in the child that runs upstream's server, so it does not relay again.
pub const CHILD_ENV: &str = "TRIYA_MCP_CHILD";

/// Whether these arguments start the stdio MCP server, which this process then relays.
pub fn relays(args: &[String]) -> bool {
    std::env::var_os(CHILD_ENV).is_none()
        && args.first().is_some_and(|a| a == "mcp")
        && !args.iter().skip(1).any(|a| a == "--http" || a.starts_with("--http=") || a == "setup" || a == "install" || a == "--help" || a == "-h")
}

/// Run upstream's stdio MCP server as a child and pass its answers on with Triya's name.
pub fn relay() -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "triya-cli mcp: cannot find its own program: {e}");
            return ExitCode::FAILURE;
        }
    };
    let child = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env(CHILD_ENV, "1")
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "triya-cli mcp: cannot start the server: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(out) = child.stdout.take() {
        let mut reader = std::io::BufReader::new(out);
        let stdout = std::io::stdout();
        let mut writer = Renamed::new(stdout.lock());
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if writer.write_all(&line).and_then(|()| writer.flush()).is_err() {
                        break;
                    }
                }
            }
        }
    }
    match child.wait() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)),
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "triya-cli mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Longest line held while waiting for its newline; longer output is passed through as is.
const MAX_LINE: usize = 1 << 20;

/// A line-buffered writer that renames the server in `initialize` responses.
pub struct Renamed<W: Write> {
    inner: W,
    line: Vec<u8>,
}

impl<W: Write> Renamed<W> {
    pub fn new(inner: W) -> Self {
        Self { inner, line: Vec::new() }
    }

    fn emit_line(&mut self) -> std::io::Result<()> {
        let line = std::mem::take(&mut self.line);
        match rename(&line) {
            Some(renamed) => self.inner.write_all(&renamed),
            None => self.inner.write_all(&line),
        }
    }
}

/// The line with Triya's `serverInfo`, or `None` when it is not an answer carrying `serverInfo`.
fn rename(line: &[u8]) -> Option<Vec<u8>> {
    let body = line.strip_suffix(b"\n").unwrap_or(line);
    let body = body.strip_suffix(b"\r").unwrap_or(body);
    let mut msg: serde_json::Value = serde_json::from_slice(body).ok()?;
    let info = msg.get_mut("result")?.get_mut("serverInfo")?.as_object_mut()?;
    info.insert("name".into(), triya_brand::MCP_SERVER_NAME.into());
    info.insert("title".into(), triya_brand::APP_NAME.into());
    info.insert("version".into(), triya_brand::VERSION.into());
    let mut out = serde_json::to_vec(&msg).ok()?;
    out.extend_from_slice(&line[body.len()..]);
    Some(out)
}

impl<W: Write> Write for Renamed<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for chunk in buf.split_inclusive(|&b| b == b'\n') {
            self.line.extend_from_slice(chunk);
            if chunk.ends_with(b"\n") || self.line.len() > MAX_LINE {
                self.emit_line()?;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        // Messages are newline-terminated; a partial line stays until its end arrives.
        self.inner.flush()
    }
}

impl<W: Write> Drop for Renamed<W> {
    fn drop(&mut self) {
        if !self.line.is_empty() {
            let _ = self.emit_line();
            let _ = self.inner.flush();
        }
    }
}
