<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Hosting the web app on Cloudflare

The workflow `.github/workflows/triya-cloudflare.yml` builds the web app on every push to `main`
(and on demand from the Actions tab) and deploys it to Cloudflare Workers:

- `https://triya-solid.openengtools.com/` — the app itself (`?sample=vessel-a&regenerate` opens
  and builds a sample). The old `/app/` address redirects there (`triya/apps/triya-web/_redirects`).

It is the web app's only deploy: the GitHub Pages workflow was retired on 5 Dec 2026. The same
workflow builds and tests the site (no deploy) on pull requests that are ready for review and touch
the web shell, the offline test or the icons, or carry the `full-ci` label, and checks the Worker on
pull requests that touch `triya/cloudflare/`. A newer push to `main` cancels a deploy still running.

The Worker is also reachable at `https://triya-solid.<your-subdomain>.workers.dev/`. The custom
domain is set in `triya/cloudflare/wrangler.toml` (`routes`, `custom_domain = true`): the first
deploy creates its DNS record and certificate, because openengtools.com is on Cloudflare's
nameservers.

## One-time setup (owner)

A step-by-step version, written for someone new to Cloudflare,
is the guide [Deploy Triya Solid to Cloudflare](https://claude.ai/artifact/C3pyuSiWdnYozg652nePzQ).
In short:

1. **Account and subdomain.** Create a Cloudflare account (the free plan is enough). Open
   Compute (Workers) → Workers & Pages and pick the account's **workers.dev subdomain** (or
   *Change* next to *Your subdomain*). The first deploy from CI fails without one: Wrangler would
   ask for it interactively.
2. **R2.** Storage & databases → R2 → *Purchase R2* / *Enable R2*. The checkout asks for a payment
   method even though the free allowance (10 GB-month, 1 M class A, 10 M class B operations)
   covers Triya. The workflow creates the bucket `triya-solid-wasm` itself.
3. **API token.** My Profile → API Tokens → Create Token → template **Edit Cloudflare Workers**.
   It must include Account · Workers Scripts · Edit, Account · Workers R2 Storage · Edit,
   Account · Account Settings · Read, User · Memberships · Read and User · User Details · Read
   (add any that is missing). For the custom domain add **Zone · Workers Routes · Edit** and
   **Zone · DNS · Edit**. Account resources: your account; zone resources: *All zones* (or at least
   openengtools.com). No IP filter (GitHub's runners change address).
4. **Account ID.** Workers & Pages → *Account details* → copy *Account ID* (or Ctrl + K →
   "Copy account ID").
5. **Secrets.** GitHub → repository Settings → Secrets and variables → Actions → New repository
   secret: `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`.
6. **Deploy.** Actions → Triya Cloudflare → Run workflow (main). About 40 minutes; the steps
   *Upload the wasm to R2* and *Deploy* must be green (skipped means the secrets were not seen).
   The Deploy step's log ends with the address. Every later push to `main` that touches the app
   deploys again.

Custom domain: `triya-solid.openengtools.com` comes from `wrangler.toml`, so there is nothing to
click. If the Deploy step fails on it (a token without the two Zone permissions, or a DNS record
of that name that already exists), fix the token or delete the old record and re-run. To move the
site to another name, change `routes` in `wrangler.toml` and `triya-brand::HOMEPAGE`; the app
itself uses relative URLs, so the build does not change. Check the custom domain under Workers &
Pages → triya-solid → Settings → Domains & Routes.

Without the two secrets a push to `main` builds nothing; a manual run still builds and tests the site
and skips the deploy.

### When a deploy fails

| Log says | Cause | Fix |
| --- | --- | --- |
| `Authentication error [code: 10000]` | token wrong or a permission missing | new token from the template (step 3), replace the secret |
| `Please enable R2 through the Cloudflare Dashboard` (10042) | R2 not enabled | step 2, re-run |
| `register a workers.dev subdomain` | no subdomain yet | step 1, re-run |
| `Could not route to /accounts/…` | wrong account ID | step 4, replace the secret |
| `A DNS record managed by Workers already exists` or a custom-domain error | old record of that name, or token lacks Zone · DNS / Workers Routes | delete the record in DNS, or add the permissions (step 3), re-run |
| Offline/update test: `the worker retires` timed out | known timing flake (~1 run in 8) | re-run failed jobs |

## Old builds in R2

Each deploy uploads one `<name>-<hash>.wasm.br` of about 45 MB. After the deploy the step
*Delete old builds from R2* (`triya/ci/prune-r2.py`, Cloudflare's REST API, standard-library
Python) keeps the build just deployed and the 3 newest others, and deletes older `.wasm.br`
objects; anything else in the bucket is left alone. It refuses to delete anything when the current
build is not in the listing, and a failure is a warning, never a failed deploy.

## The site root is the app

Since the beta (UX item U1, Dec 2026) the site root serves the app itself: one click less on every
visit. What the old landing page said comes once, as the app's first-visit welcome card
(`triya_ui::welcome`: what Triya does, start from a template, an exchanger or a sample, the
tutorials, Install app, the geometry-only note). Search engines and link previews read the
description, Open Graph tags and the `<noscript>` text in `index.html`. `/app/…` redirects to `/…`
with a 301 (`_redirects`, Cloudflare's static-asset redirects), for links written before.

## Why there is a Worker

Cloudflare refuses any static file over 25 MiB, and since SolidCraft v0.53 the app's WebAssembly
is ~181 MiB (43 MiB as brotli, 63 MiB as gzip). The workflow uploads it to the R2 bucket
`triya-solid-wasm` as `<name>.wasm.br` and leaves it out of the static files. Every other file is
served by Cloudflare directly; a request for `<name>.wasm` matches no file and reaches the Worker
(`triya/cloudflare/src/lib.rs`), which returns the brotli bytes from R2 unchanged with
`Content-Encoding: br`, and the browser unpacks them. (Without the R2 object it falls back to a
`<name>.wasm.gz` among the static files, the v0.22 layout.) The address stays the same, so offline
use and updates through `sw.js` work as on any static host. Old builds' objects are deleted after
each deploy, all but the newest few (above).

The Worker is Rust (`worker` crate, MIT OR Apache-2.0), built by `worker-build` at deploy time;
the small JavaScript loader it generates is build output, like Trunk's, and is not committed.
`triya/cloudflare` is its own Cargo workspace, so `cargo xtask ci` does not build it.

## Trying it locally

```sh
cd triya/apps/triya-web && trunk build --release && cd -
mkdir -p site && cp -r dist/triya-web/. site/ && cp triya/apps/triya-web/_redirects site/
for w in site/*.wasm; do brotli -q 11 -o "$w.br" "$w" && rm "$w"; done
cd triya/cloudflare
for f in ../../site/*.br; do npx wrangler@4 r2 object put "triya-solid-wasm/$(basename "$f")" --file "$f" --local; done
rm ../../site/*.br && npx wrangler@4 dev
```

Checked 2026-10-22 (v0.22, gzip in the static files): through `wrangler dev`, the `.wasm` arrives
as 14.5 MB gzip, unpacks to the exact 43.3 MB build, and vessel A's shell regenerates in Chrome in
7.3 s. Checked 2026-12-01 (v0.53, R2): through `wrangler dev` with a local bucket, the `.wasm`
arrives as 51.2 MB brotli (quality 9 here; CI uses 11, ~45 MB), `Content-Encoding: br`, and unpacks
byte for byte to the build; a missing name is a 404. The first real deploy waits for the icon
replacement and the Cloudflare secrets.
