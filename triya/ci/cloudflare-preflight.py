#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Is the Cloudflare side ready for a deploy? Answers in seconds, before the 20-minute web build.

Checks the API token, the account that holds the site's domain, R2, Workers and the site's
address, with read-only requests, and says in plain words what the owner has to do
(triya/docs/cloudflare.md, "One-time setup"). Never prints the token or the account ID: the
repository is public and so are its logs.

Usage: cloudflare-preflight.py [--need-secrets] [--host H] [--zone Z] [--worker W]
Environment: CLOUDFLARE_API_TOKEN; CLOUDFLARE_ACCOUNT_ID is optional (the account that holds the
domain is used). Under GitHub Actions it writes the table to the run's summary, the output
`ready` (true/false), and CLOUDFLARE_ACCOUNT_ID, masked, for the next steps.
Exit code: 0 ready, or no token yet (1 with --need-secrets); 1 when a deploy would fail.
"""

import argparse
import json
import os
import sys
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.cloudflare.com/client/v4"
DOH = "https://cloudflare-dns.com/dns-query"
OK, WARN, FAIL = "ok", "warning", "to do"


def fetch(url, headers):
    """(HTTP status, parsed JSON); an HTTP error's JSON body counts as an answer."""
    req = urllib.request.Request(url, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, json.loads(resp.read() or b"{}")
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read() or b"{}")
        except ValueError:
            return e.code, {}


def codes(body):
    return {e.get("code") for e in body.get("errors") or [] if isinstance(e, dict)}


def check(token, account, host, zone, worker, get=fetch):
    """The checks, in order: a list of (state, what, detail), and the account ID to deploy to."""
    out = []

    def api(path, **query):
        url = f"{API}{path}" + ("?" + urllib.parse.urlencode(query) if query else "")
        return get(url, {"Authorization": f"Bearer {token}"})

    # The zone first: it says which account the site belongs to, and needs a working token.
    status, body = api("/zones", name=zone)
    if status in (400, 401, 403) and not body.get("success"):
        out.append((FAIL, "API token", "Cloudflare does not accept it. Create a new token and replace the secret CLOUDFLARE_API_TOKEN (paste only the token, no spaces)."))
        return out, ""
    zones = body.get("result") or []
    out.append((OK, "API token", "accepted by Cloudflare"))
    if not zones:
        out.append((FAIL, f"Domain {zone}", "The token cannot see it. Either the token was made in another Cloudflare account than the one that holds the domain, or its Zone Resources are not 'All zones'."))
        return out, ""
    owner = (zones[0].get("account") or {}).get("id", "")
    if zones[0].get("status") != "active":
        out.append((FAIL, f"Domain {zone}", f"its status on Cloudflare is '{zones[0].get('status')}', not 'active'."))
    else:
        out.append((OK, f"Domain {zone}", "active on Cloudflare"))
    if account and account != owner:
        out.append((FAIL, "Account ID", f"CLOUDFLARE_ACCOUNT_ID is not the account that holds {zone}. Delete that secret; the workflow finds the account itself."))
    account = owner

    status, body = api(f"/zones/{zones[0].get('id')}/workers/routes")
    if status != 200:
        out.append((FAIL, "Permission Workers Routes", "missing on the token (Zone, Workers Routes, Edit): needed for the site's address."))
    else:
        out.append((OK, "Permission Workers Routes", "present"))

    status, body = api(f"/accounts/{account}/workers/scripts")
    if status != 200:
        out.append((FAIL, "Permission Workers Scripts", "missing on the token (Account, Workers Scripts, Edit)."))
        deployed = False
    else:
        deployed = any(s.get("id") == worker for s in body.get("result") or [])
        out.append((OK, "Permission Workers Scripts", "present; " + ("the site has been deployed before" if deployed else "this will be the first deploy")))

    status, body = api(f"/accounts/{account}/r2/buckets")
    if 10042 in codes(body):
        out.append((FAIL, "R2 storage", "not switched on. In Cloudflare open Storage & databases, R2, and complete the checkout (free allowance; it asks for a card)."))
    elif status != 200:
        out.append((FAIL, "Permission R2 Storage", "missing on the token (Account, Workers R2 Storage, Edit)."))
    else:
        out.append((OK, "R2 storage", "switched on"))

    # Wrangler replaces an existing DNS record of this name without asking when it runs in CI.
    status, body = api(f"/accounts/{account}/workers/domains", hostname=host)
    services = [d.get("service") for d in body.get("result") or [] if d.get("hostname") == host] if status == 200 else []
    if services and services != [worker]:
        out.append((FAIL, f"Address {host}", "already belongs to another Worker of this account; the deploy would take it over."))
    elif services:
        out.append((OK, f"Address {host}", "connected to the site"))
    else:
        _, dns = get(f"{DOH}?" + urllib.parse.urlencode({"name": host, "type": "A"}), {"Accept": "application/dns-json"})
        if dns.get("Status") == 3:  # NXDOMAIN
            out.append((OK, f"Address {host}", "free; the first deploy creates it"))
        else:
            out.append((WARN, f"Address {host}", "a DNS record of this name exists already; the deploy replaces it."))
    return out, account


def report(rows, title):
    lines = [f"### {title}", "", "| | Check | Result |", "|---|---|---|"]
    for state, what, detail in rows:
        lines.append(f"| {state} | {what} | {detail} |")
        print(f"{state:8} {what}: {detail}")
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")


def github(variable, line):
    path = os.environ.get(variable)
    if path:
        with open(path, "a", encoding="utf-8") as f:
            f.write(line + "\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default="triya-solid.openengtools.com")
    ap.add_argument("--zone", default="openengtools.com")
    ap.add_argument("--worker", default="triya-solid")
    ap.add_argument("--need-secrets", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    token = os.environ.get("CLOUDFLARE_API_TOKEN", "").strip()
    if not token:
        report([(FAIL, "API token", "The repository secret CLOUDFLARE_API_TOKEN does not exist yet (triya/docs/cloudflare.md, One-time setup).")], "Cloudflare is not set up yet")
        print("::notice title=Cloudflare::No CLOUDFLARE_API_TOKEN secret yet: nothing can be deployed.")
        github("GITHUB_OUTPUT", "ready=false")
        return 1 if args.need_secrets else 0
    try:
        rows, account = check(token, os.environ.get("CLOUDFLARE_ACCOUNT_ID", "").strip(), args.host, args.zone, args.worker)
    except (urllib.error.URLError, ValueError, TimeoutError) as e:
        print(f"::error title=Cloudflare::Cloudflare's API did not answer: {e}")
        return 1
    bad = [r for r in rows if r[0] == FAIL]
    report(rows, "Cloudflare needs attention" if bad else "Cloudflare is ready for a deploy")
    for _, what, detail in bad:
        print(f"::error title=Cloudflare: {what}::{detail}")
    if account:
        if os.environ.get("GITHUB_ACTIONS"):
            print(f"::add-mask::{account}")
        github("GITHUB_ENV", f"CLOUDFLARE_ACCOUNT_ID={account}")
    github("GITHUB_OUTPUT", f"ready={'false' if bad else 'true'}")
    return 1 if bad else 0


def self_test():
    good = {
        "/zones": (200, {"success": True, "result": [{"id": "z", "status": "active", "account": {"id": "acc"}}]}),
        "/zones/z/workers/routes": (200, {"success": True, "result": []}),
        "/accounts/acc/workers/scripts": (200, {"success": True, "result": []}),
        "/accounts/acc/r2/buckets": (200, {"success": True, "result": {"buckets": []}}),
        "/accounts/acc/workers/domains": (200, {"success": True, "result": []}),
        "dns": (200, {"Status": 3}),
    }

    def run(account="", **change):
        answers = {**good, **{k: v for k, v in change.items()}}

        def get(url, _headers):
            return answers["dns"] if url.startswith(DOH) else answers[url.removeprefix(API).split("?")[0]]

        rows, found = check("t", account, "h.example", "example", "w", get)
        return [r[1] for r in rows if r[0] == FAIL], [r[1] for r in rows if r[0] == WARN], found

    assert run() == ([], [], "acc"), run()
    assert run("acc") == ([], [], "acc")
    assert run("other")[0] == ["Account ID"]
    denied = (403, {"success": False, "errors": [{"code": 10000}]})
    assert run(**{"/zones": (403, {"success": False, "errors": [{"code": 9109}]})}) == (["API token"], [], "")
    assert run(**{"/zones": (200, {"success": True, "result": []})})[0] == ["Domain example"]
    assert run(**{"/accounts/acc/r2/buckets": (403, {"success": False, "errors": [{"code": 10042}]})})[0] == ["R2 storage"]
    assert run(**{"/accounts/acc/r2/buckets": denied})[0] == ["Permission R2 Storage"]
    assert run(**{"/zones/z/workers/routes": denied})[0] == ["Permission Workers Routes"]
    assert run(**{"/accounts/acc/workers/scripts": denied})[0] == ["Permission Workers Scripts"]
    assert run(dns=(200, {"Status": 0}))[1] == ["Address h.example"]
    taken = (200, {"success": True, "result": [{"hostname": "h.example", "service": "blog"}]})
    assert run(**{"/accounts/acc/workers/domains": taken})[0] == ["Address h.example"]
    print("cloudflare-preflight self-test ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
