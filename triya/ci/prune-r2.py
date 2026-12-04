#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya CAD 3D contributors
"""Delete old web-app builds from the R2 bucket the Cloudflare Worker serves the wasm from.

Every deploy uploads `<name>-<hash>.wasm.br` (about 45 MB) to the bucket; nothing else removes
them, and R2's free allowance is 10 GB. This keeps the files named on the command line (the build
just deployed) and the `--keep` newest others (pages still open on an older build, and installed
apps that have not updated yet, may still ask for theirs), and deletes the rest of the `.wasm.br`
objects. Any other object is left alone.

Usage: prune-r2.py <bucket> --keep 3 [--dry-run] <current-key>...
Needs CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID. Uses Cloudflare's REST API (list and delete
objects), standard library only. Exits 0 on any API trouble after printing a warning: a failed
clean-up must never fail a deploy that already succeeded.
"""

import argparse
import json
import os
import sys
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.cloudflare.com/client/v4"


def call(method, path, token, query=None):
    url = f"{API}{path}"
    if query:
        url += "?" + urllib.parse.urlencode(query)
    req = urllib.request.Request(url, method=method, headers={"Authorization": f"Bearer {token}"})
    with urllib.request.urlopen(req, timeout=60) as resp:
        body = resp.read()
    return json.loads(body) if body else {}


def list_objects(account, bucket, token):
    path = f"/accounts/{account}/r2/buckets/{urllib.parse.quote(bucket, safe='')}/objects"
    out, cursor = [], None
    for _ in range(100):  # 100 pages of 1,000 is far beyond any real bucket here
        query = {"per_page": 1000}
        if cursor:
            query["cursor"] = cursor
        page = call("GET", path, token, query)
        if not page.get("success", False):
            raise RuntimeError(f"list failed: {page.get('errors')}")
        out.extend(page.get("result") or [])
        info = page.get("result_info") or {}
        cursor = info.get("cursor")
        if not cursor or not info.get("is_truncated", True):
            break
    return out


def plan(objects, current, keep):
    """The keys to delete: `.wasm.br` objects that are neither current nor among the `keep`
    newest of the others. `last_modified` is ISO 8601, so it sorts as text."""
    old = [o for o in objects if str(o.get("key", "")).endswith(".wasm.br") and o.get("key") not in current]
    old.sort(key=lambda o: str(o.get("last_modified", "")), reverse=True)
    return [o["key"] for o in old[keep:]]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bucket")
    ap.add_argument("current", nargs="*")
    ap.add_argument("--keep", type=int, default=3)
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    token, account = os.environ.get("CLOUDFLARE_API_TOKEN", ""), os.environ.get("CLOUDFLARE_ACCOUNT_ID", "")
    if not token or not account:
        print("::notice::no Cloudflare credentials; R2 clean-up skipped")
        return 0
    if not args.current:
        print("::warning::no current build named; R2 clean-up skipped so the live wasm is never deleted")
        return 0
    try:
        objects = list_objects(account, args.bucket, token)
        names = {str(o.get("key")) for o in objects}
        missing = [c for c in args.current if c not in names]
        if missing:
            print(f"::warning::the current build is not in the bucket ({missing}); R2 clean-up skipped")
            return 0
        doomed = plan(objects, set(args.current), max(args.keep, 0))
        print(f"{len(objects)} objects; keeping {args.current} and the {args.keep} newest others; deleting {len(doomed)}")
        for key in doomed:
            print(("would delete " if args.dry_run else "delete ") + key)
            if not args.dry_run:
                path = f"/accounts/{account}/r2/buckets/{urllib.parse.quote(args.bucket, safe='')}/objects/{urllib.parse.quote(key, safe='')}"
                call("DELETE", path, token)
    except (urllib.error.URLError, RuntimeError, ValueError, KeyError) as e:
        print(f"::warning::R2 clean-up failed, nothing more deleted: {e}")
    return 0


def self_test():
    objs = [
        {"key": "a-1.wasm.br", "last_modified": "2026-12-01T10:00:00Z"},
        {"key": "a-2.wasm.br", "last_modified": "2026-12-02T10:00:00Z"},
        {"key": "a-3.wasm.br", "last_modified": "2026-12-03T10:00:00Z"},
        {"key": "a-4.wasm.br", "last_modified": "2026-12-04T10:00:00Z"},
        {"key": "a-5.wasm.br", "last_modified": "2026-11-30T10:00:00Z"},
        {"key": "notes.txt", "last_modified": "2020-01-01T00:00:00Z"},
    ]
    # The current build is the oldest by date (a re-run of an old commit): still kept.
    assert plan(objs, {"a-5.wasm.br"}, 2) == ["a-2.wasm.br", "a-1.wasm.br"], plan(objs, {"a-5.wasm.br"}, 2)
    assert plan(objs, {"a-4.wasm.br"}, 3) == ["a-5.wasm.br"]
    assert plan(objs, {"a-4.wasm.br"}, 10) == []
    assert "notes.txt" not in plan(objs, set(), 0)
    print("prune-r2 self-test ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
