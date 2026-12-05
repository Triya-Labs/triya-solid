// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! "A new version is ready" (beta UX U6): notices that a newer build was deployed while this page
//! is open, and says so once it can start (`triya_ui::welcome::Prompts`).
//!
//! The service worker (sw.js) keeps each build whole before it is used, and a launch starts the
//! newest kept build; but browsers look for a new worker only when a page loads (or once a day),
//! so a page open for hours never hears of a deploy. Here the page asks the site's `build.json`
//! (written by `cargo xtask web-offline`) a minute after it starts, then every half hour and when
//! it comes back into view (at most every five minutes). When that build does not hold this
//! page's own `.wasm`, it is another build: the page asks the worker to update, and the notice
//! shows once the worker has kept that build whole (its cache carries `build-complete`), so Reload
//! starts it at once, offline too. Without a worker (a development build) a different build is
//! ready as soon as it is deployed.

#[cfg(target_arch = "wasm32")]
pub use web::start;

/// The file name at the end of a URL or path, without its query.
pub fn file_name(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    path.rsplit('/').next().unwrap_or_default()
}

/// The deployed build's version when it is another build than the one whose `.wasm` is
/// `own_wasm` (a file name); None when it is this one, or `build.json` is not one.
pub fn other_build(build: &serde_json::Value, own_wasm: &str) -> Option<String> {
    let version = build.get("version")?.as_str()?;
    let files = build.get("files")?.as_array()?;
    if own_wasm.is_empty() || !own_wasm.ends_with(".wasm") {
        return None;
    }
    let ours = files.iter().filter_map(|f| f.get("file")?.as_str()).any(|f| file_name(f) == own_wasm);
    (!ours).then(|| version.to_owned())
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::Cell;
    use std::rc::Rc;

    use js_sys::{Function, Promise, Reflect};
    use wasm_bindgen::{JsCast as _, JsValue};
    use wasm_bindgen_futures::JsFuture;

    const FIRST_MS: i32 = 60_000;
    const EVERY_MS: f64 = 30.0 * 60_000.0;
    const VISIBLE_AFTER_MS: f64 = 5.0 * 60_000.0;
    /// While the worker keeps a new build, look again this often.
    const KEEPING_MS: i32 = 60_000;

    /// Start watching; the flag turns true (and the window is drawn again) once a newer build is ready.
    pub fn start(ctx: &egui::Context) -> Rc<Cell<bool>> {
        let ready = Rc::new(Cell::new(false));
        let (flag, ctx) = (ready.clone(), ctx.clone());
        let wake = Rc::new(Cell::new(false));
        if let Some(window) = web_sys::window() {
            let wake = wake.clone();
            let on_visible = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || wake.set(true));
            if let Some(document) = window.document() {
                let _ = document.add_event_listener_with_callback("visibilitychange", on_visible.as_ref().unchecked_ref());
            }
            // Lives as long as the page.
            on_visible.forget();
        }
        wasm_bindgen_futures::spawn_local(async move {
            sleep(FIRST_MS).await;
            let mut last = f64::NEG_INFINITY;
            loop {
                let now = js_sys::Date::now();
                let visible = web_sys::window().and_then(|w| w.document()).is_some_and(|d| !d.hidden());
                let due = now - last >= EVERY_MS || (wake.replace(false) && visible && now - last >= VISIBLE_AFTER_MS);
                if due {
                    last = now;
                    match check().await {
                        Some(true) => {
                            flag.set(true);
                            ctx.request_repaint();
                            return;
                        }
                        // Being kept: look again soon.
                        Some(false) => last = now - EVERY_MS + f64::from(KEEPING_MS),
                        None => {}
                    }
                }
                sleep(KEEPING_MS).await;
            }
        });
        ready
    }

    /// Some(true): another build is ready to start; Some(false): another build is deployed and the
    /// worker is keeping it; None: this build is the deployed one (or nothing could be read).
    async fn check() -> Option<bool> {
        let window = web_sys::window()?;
        let base = web_sys::Url::new_with_base("./", &window.location().href().ok()?).ok()?;
        let own = own_wasm(&window)?;
        let url = format!("build.json?t={}", js_sys::Date::now());
        let response: web_sys::Response = JsFuture::from(window.fetch_with_str(&url)).await.ok()?.dyn_into().ok()?;
        if !response.ok() {
            return None;
        }
        let text = JsFuture::from(response.text().ok()?).await.ok()?.as_string()?;
        let build: serde_json::Value = serde_json::from_str(&text).ok()?;
        let version = super::other_build(&build, super::file_name(&own))?;
        let navigator = window.navigator();
        let workers = Reflect::get(&navigator, &"serviceWorker".into()).ok().filter(|v| !v.is_undefined())?;
        let controlled = Reflect::get(&workers, &"controller".into()).ok().is_some_and(|c| !c.is_null() && !c.is_undefined());
        if !controlled {
            return Some(true);
        }
        // The cache sw.js keeps that build in, and the entry that marks it whole.
        let cache = format!("solidcraft-app {} {version}", base.pathname());
        let complete = format!("{}build-complete", base.href());
        if kept(&window, &cache, &complete).await {
            return Some(true);
        }
        update_worker(&workers).await;
        Some(false)
    }

    /// This page's own `.wasm`: Trunk's preload link, else the resources the page loaded.
    fn own_wasm(window: &web_sys::Window) -> Option<String> {
        let document = window.document()?;
        if let Ok(Some(link)) = document.query_selector("link[href$='.wasm']")
            && let Some(href) = link.get_attribute("href")
        {
            return Some(href);
        }
        let entries = window.performance()?.get_entries_by_type("resource");
        entries
            .iter()
            .filter_map(|e| Reflect::get(&e, &"name".into()).ok()?.as_string())
            .find(|n| n.split(['?', '#']).next().is_some_and(|p| p.ends_with(".wasm")))
    }

    /// `caches.match(entry, {cacheName})` finds the entry.
    async fn kept(window: &web_sys::Window, cache: &str, entry: &str) -> bool {
        let Ok(caches) = Reflect::get(window, &"caches".into()) else { return false };
        let options = js_sys::Object::new();
        if Reflect::set(&options, &"cacheName".into(), &cache.into()).is_err() {
            return false;
        }
        let found = call(&caches, "match", &[entry.into(), options.into()]);
        match found {
            Some(p) => JsFuture::from(p).await.is_ok_and(|v| !v.is_undefined() && !v.is_null()),
            None => false,
        }
    }

    /// Ask the browser to look for a new service worker now (`registration.update()`).
    async fn update_worker(workers: &JsValue) {
        let Some(p) = call(workers, "getRegistration", &[]) else { return };
        let Ok(registration) = JsFuture::from(p).await else { return };
        if registration.is_undefined() || registration.is_null() {
            return;
        }
        if let Some(p) = call(&registration, "update", &[]) {
            // A failed update (offline) is tried again with the next check.
            let _ = JsFuture::from(p).await;
        }
    }

    /// `target[name](...args)` when it returns a promise.
    fn call(target: &JsValue, name: &str, args: &[JsValue]) -> Option<Promise> {
        let f: Function = Reflect::get(target, &name.into()).ok()?.dyn_into().ok()?;
        let args: js_sys::Array = args.iter().collect();
        f.apply(target, &args).ok()?.dyn_into().ok()
    }

    async fn sleep(ms: i32) {
        let p = Promise::new(&mut |resolve, _| {
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
            }
        });
        let _ = JsFuture::from(p).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn another_build_is_one_without_this_pages_wasm() {
        let build =
            json!({"version": "0.55.0-abc", "files": [{"file": "index.html", "sha256": "x"}, {"file": "triya-web-111_bg.wasm", "sha256": "y"}]});
        assert_eq!(other_build(&build, "triya-web-111_bg.wasm"), None);
        assert_eq!(other_build(&build, "triya-web-222_bg.wasm").as_deref(), Some("0.55.0-abc"));
        assert_eq!(other_build(&build, ""), None, "own file unknown: never a notice");
        assert_eq!(other_build(&json!({"files": []}), "a.wasm"), None);
        assert_eq!(file_name("https://x.example/app/triya-web-1_bg.wasm?v=2"), "triya-web-1_bg.wasm");
        assert_eq!(file_name("./triya-web-1_bg.wasm"), "triya-web-1_bg.wasm");
    }
}
