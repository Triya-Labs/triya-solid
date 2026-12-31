#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Is the deployed web app whole? Checks a served site over HTTP (triya/docs/cloudflare.md).

The app installs and works offline only if the browser can download every file that `build.json`
lists with exactly the listed bytes (sw.js checks each SHA-256). Anything between the build and the
browser that changes a file, such as Cloudflare rewriting HTML, breaks that without any error on
the page, so this fetches every listed file as a browser would and compares. It also checks how the
WebAssembly is delivered, the old /app/ links, the manifest and what a missing file answers.

Usage:
  check-site.py <url> [--build <build.json of the build just deployed>] [--wait SECONDS]
  check-site.py --make-stub <site-dir> <r2-dir>
      writes a tiny stand-in site, laid out as the deploy workflow lays out the real one
Needs the `brotli` command to unpack the WebAssembly. Exit code 1 when anything is wrong.
"""

import argparse
import hashlib
import http.client
import json
import os
import subprocess
import sys
import time
import urllib.parse

BROWSER = {
    "User-Agent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
    "Accept-Encoding": "br, gzip",
    "Accept-Language": "en",
}
PAGE = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"


class Reply:
    def __init__(self, status, headers, body, url, hops):
        self.status, self.headers, self.raw, self.url, self.hops = status, headers, body, url, hops

    def header(self, name):
        return self.headers.get(name, "") or ""

    def body(self):
        """The bytes the page would see: unpacked."""
        how = self.header("Content-Encoding").strip().lower()
        if how == "br":
            return subprocess.run(["brotli", "-dc"], input=self.raw, stdout=subprocess.PIPE, check=True).stdout
        if how == "gzip":
            import gzip

            return gzip.decompress(self.raw)
        return self.raw


def connect(parts):
    """A connection to the site, through HTTPS_PROXY when there is one."""
    secure = parts.scheme == "https"
    proxy = urllib.parse.urlsplit(os.environ.get("HTTPS_PROXY") or os.environ.get("https_proxy") or "")
    if secure and proxy.hostname:
        conn = http.client.HTTPSConnection(proxy.hostname, proxy.port, timeout=120)
        conn.set_tunnel(parts.hostname, parts.port or 443)
        return conn
    kind = http.client.HTTPSConnection if secure else http.client.HTTPConnection
    return kind(parts.hostname, parts.port, timeout=120)


def get(url, accept="*/*", follow=5):
    hops = []
    while True:
        parts = urllib.parse.urlsplit(url)
        conn = connect(parts)
        try:
            path = parts.path or "/"
            conn.request("GET", path + (f"?{parts.query}" if parts.query else ""), headers={**BROWSER, "Accept": accept})
            resp = conn.getresponse()
            body = resp.read()
        finally:
            conn.close()
        where = resp.headers.get("Location")
        if resp.status in (301, 302, 303, 307, 308) and where and len(hops) < follow:
            url = urllib.parse.urljoin(url, where)
            hops.append((resp.status, url))
            continue
        return Reply(resp.status, resp.headers, body, url, hops)


def get_settled(url, accept, until, right):
    """`get`, asked again until the answer is `right(reply)` or the time is up. For some seconds after
    a deploy Cloudflare answers from both builds in turn: 404 for a new file that build.json already
    lists (28 Dec 2026), or the old file after the new build.json was seen (31 Dec 2026). What is
    still wrong at the end is returned as it is, so the check fails on it."""
    while True:
        reply = get(url, accept)
        if right(reply) or time.monotonic() > until:
            return reply
        time.sleep(5)


def version_of(reply):
    """The build a served build.json names, or None when it is not one."""
    try:
        return json.loads(reply.body())["version"]
    except (ValueError, KeyError, TypeError):
        return None


def check(base, expected, say, settle=0):
    """Runs every check; `say(ok, what, detail)` records one. Just after a deploy, files may be
    missing or still the old build's for up to `settle` seconds. Returns the served build.json."""
    until = time.monotonic() + settle
    page = get(base, PAGE)
    say(page.status == 200 and b"<title>Triya Solid" in page.body(), "The app's page", f"HTTP {page.status}")

    reply = get_settled(urllib.parse.urljoin(base, "build.json"), "*/*", until, lambda r: expected is None or version_of(r) == expected["version"])
    try:
        build = json.loads(reply.body())
        files = {f["file"]: f["sha256"] for f in build["files"]}
    except (ValueError, KeyError, TypeError):
        say(False, "build.json", f"HTTP {reply.status}, not a build listing")
        return None
    say(not reply.hops, "build.json", "answers directly" if not reply.hops else f"redirected to {reply.url}; launches would go to the network")
    if expected is not None:
        say(build["version"] == expected["version"], "The build that was deployed", f"site has {build['version']}, deployed {expected['version']}")

    worker = get_settled(urllib.parse.urljoin(base, "sw.js"), "*/*", until, lambda r: build["version"].encode() in r.body())
    kind = worker.header("Content-Type").split(";")[0]
    say(worker.status == 200 and "javascript" in kind and build["version"].encode() in worker.body(), "Offline worker sw.js", f"HTTP {worker.status}, {kind}")

    wrong, size = [], 0
    for name, sha in sorted(files.items()):
        r = get_settled(urllib.parse.urljoin(base, urllib.parse.quote(name)), PAGE if name.endswith(".html") else "*/*", until, lambda r, sha=sha: r.status == 200 and hashlib.sha256(r.body()).hexdigest() == sha)
        body = r.body() if r.status == 200 else b""
        size += len(r.raw)
        if r.status != 200:
            wrong.append(f"{name}: HTTP {r.status}")
        elif hashlib.sha256(body).hexdigest() != sha:
            wrong.append(f"{name}: changed on the way ({len(body)} bytes)")
        if name.endswith(".wasm"):
            how, kind = r.header("Content-Encoding"), r.header("Content-Type")
            say(how == "br" and kind == "application/wasm", "The WebAssembly", f"{len(r.raw):,} bytes sent as {how or 'nothing'}, {len(body):,} unpacked, {kind}")
    say(not wrong, "Files the offline copy needs", f"{len(files)} files, {size:,} bytes, all exactly as built" if not wrong else "; ".join(wrong[:5]))
    say(any(n.endswith(".wasm") for n in files), "build.json lists the WebAssembly", "yes" if any(n.endswith(".wasm") for n in files) else "no")

    manifest = get(urllib.parse.urljoin(base, "manifest.webmanifest"))
    try:
        m = json.loads(manifest.body())
        icons = [get(urllib.parse.urljoin(manifest.url, i["src"])).status for i in m["icons"]]
        say(m["name"] == "Triya Solid" and set(icons) == {200}, "Install manifest", f"{m['name']}, {len(icons)} icons")
    except (ValueError, KeyError, TypeError):
        say(False, "Install manifest", f"HTTP {manifest.status}, not a manifest")

    old = get(urllib.parse.urljoin(base, "/app/?sample=vessel-a"), PAGE)
    home = urllib.parse.urlsplit(old.url)
    say(old.status == 200 and home.path == "/" and home.query == "sample=vessel-a", "Old /app/ links", " to ".join(str(s) for s, _ in old.hops) + f" to {home.path}?{home.query}")

    gone = get(urllib.parse.urljoin(base, "no-such-build_bg.wasm"))
    say(gone.status == 404, "A missing build's WebAssembly", f"HTTP {gone.status}")

    parts = urllib.parse.urlsplit(base)
    if parts.scheme == "https":
        try:
            plain = get(f"http://{parts.hostname}/", PAGE, follow=0)
            ok = plain.status in (301, 307, 308) and (plain.header("Location")).startswith("https://")
            # Over plain HTTP the browser allows no offline worker and no install.
            say(True if ok else None, "http:// addresses", "redirect to https" if ok else f"HTTP {plain.status} without a redirect: turn on 'Always Use HTTPS' for the domain (SSL/TLS, Edge Certificates)")
        except OSError as e:
            say(None, "http:// addresses", f"no answer from here ({e})")
    return build


def make_stub(site, r2):
    os.makedirs(f"{site}/icons", exist_ok=True)
    os.makedirs(r2, exist_ok=True)
    wasm = b"\0asm\1\0\0\0" + bytes(200_000)
    name = f"triya-web-{hashlib.sha256(wasm).hexdigest()[:16]}_bg.wasm"
    icon = b"\x89PNG\r\n\x1a\n"
    files = {
        "index.html": b'<!doctype html><meta charset="utf-8"><title>Triya Solid</title><link rel="manifest" href="manifest.webmanifest">stub',
        "manifest.webmanifest": json.dumps({"name": "Triya Solid", "icons": [{"src": "icons/a.png"}]}).encode(),
        "icons/a.png": icon,
        name: wasm,
    }
    listing = [{"file": n, "sha256": hashlib.sha256(b).hexdigest()} for n, b in sorted(files.items())]
    build = json.dumps({"version": "stub-1", "files": listing}).encode()
    files["build.json"], files["sw.js"] = build, b'const VERSION = "stub-1";'
    for n, body in files.items():
        with open(f"{site}/{n}", "wb") as f:
            f.write(body)
    subprocess.run(["brotli", "-f", "-q", "5", "-o", f"{r2}/{name}.br", f"{site}/{name}"], check=True)
    os.remove(f"{site}/{name}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("where", nargs="+")
    ap.add_argument("--build")
    ap.add_argument("--wait", type=int, default=0, help="keep trying this long for the first good answer (a new address needs a few minutes)")
    ap.add_argument("--make-stub", action="store_true")
    args = ap.parse_args()
    if args.make_stub:
        make_stub(*args.where)
        return 0
    base = args.where[0].rstrip("/") + "/"
    expected = None
    if args.build:
        with open(args.build, encoding="utf-8") as f:
            expected = json.load(f)
    until = time.monotonic() + args.wait
    while True:
        try:
            reply = get(urllib.parse.urljoin(base, "build.json"))
            if reply.status == 200 and (expected is None or json.loads(reply.body())["version"] == expected["version"]):
                break
            why = f"HTTP {reply.status}" if reply.status != 200 else "still an older build"
        except (OSError, http.client.HTTPException, ValueError, KeyError) as e:
            why = str(e)
        if time.monotonic() > until:
            print(f"::error title=Live site::{base} does not serve the build: {why}")
            return 1
        time.sleep(10)

    rows = []

    def say(ok, what, detail):
        rows.append((ok, what, detail))
        print(f"{ {True: 'ok', False: 'WRONG', None: 'note'}[ok]:6} {what}: {detail}", flush=True)
        if ok is False:
            print(f"::error title=Live site: {what}::{detail}")
        elif ok is None:
            print(f"::warning title=Live site: {what}::{detail}")

    check(base, expected, say, settle=min(args.wait, 120))
    bad = any(ok is False for ok, _, _ in rows)
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as f:
            f.write(f"### {base} {'has problems' if bad else 'is whole'}\n\n| | Check | Result |\n|---|---|---|\n")
            for ok, what, detail in rows:
                f.write(f"| { {True: 'ok', False: '**wrong**', None: 'note'}[ok]} | {what} | {detail} |\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
