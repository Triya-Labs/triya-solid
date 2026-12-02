// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors

//! Serves the web app's WebAssembly from R2.
//!
//! Cloudflare rejects static files over 25 MiB, and since SolidCraft v0.53 the app's `.wasm` is
//! ~181 MiB (43 MiB as brotli, 63 MiB as gzip), so the deploy workflow puts `<name>.wasm.br` into
//! the R2 bucket bound as `WASM` instead of the static files. Every other file is served by
//! Cloudflare without running this Worker; a request for `<name>.wasm` matches no file, so it lands
//! here and gets the brotli bytes as they are, labelled `Content-Encoding: br`, which the browser
//! unpacks. A build small enough for the static files may still ship `<name>.wasm.gz` there.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use worker::{EncodeBody, Env, Headers, Request, Response, ResponseBody, ResponseBuilder, Result, event};

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: worker::Context) -> Result<Response> {
    let assets = env.assets("ASSETS")?;
    let url = req.url()?;
    if !url.path().ends_with(".wasm") {
        return assets.fetch_request(req).await;
    }
    // Trunk names the file after its contents, so its last path segment is the key.
    let name = url.path().rsplit('/').next().unwrap_or_default();
    if let Some(body) = from_r2(&env, &format!("{name}.br")).await? {
        return wasm(body, "br");
    }
    let mut gz = url.clone();
    gz.set_path(&format!("{}.gz", url.path()));
    let found = assets.fetch(gz.to_string(), None).await?;
    if found.status_code() != 200 {
        return Response::error("Not found", 404);
    }
    let (_, body) = found.into_parts();
    wasm(body, "gzip")
}

/// The object's body, or `None` when the bucket has no such object.
async fn from_r2(env: &Env, key: &str) -> Result<Option<ResponseBody>> {
    let Some(object) = env.bucket("WASM")?.get(key).execute().await? else { return Ok(None) };
    object.body().map(|b| b.response_body()).transpose()
}

/// The compressed bytes unchanged, labelled so that the browser unpacks them.
fn wasm(body: ResponseBody, encoding: &str) -> Result<Response> {
    let headers = Headers::new();
    headers.set("Content-Type", "application/wasm")?;
    headers.set("Content-Encoding", encoding)?;
    // Trunk puts a content hash in the file name, so a name never changes meaning.
    headers.set("Cache-Control", "public, max-age=31536000, immutable")?;
    Ok(ResponseBuilder::new().with_headers(headers).with_encode_body(EncodeBody::Manual).body(body))
}
