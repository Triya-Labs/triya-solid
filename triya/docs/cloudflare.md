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

The custom domain is set in `triya/cloudflare/wrangler.toml` (`routes`, `custom_domain = true`):
the first deploy creates its DNS record and certificate, because openengtools.com is on
Cloudflare's nameservers. It is the only address (`workers_dev = false`): an installed app and the
designs saved in the browser belong to the address they came from, so a second one would split them.

## One-time setup (owner)

The guide [Deploy Triya Solid to Cloudflare](https://claude.ai/artifact/C3pyuSiWdnYozg652nePzQ)
has the links and a token page with the permissions filled in. In short:

1. **R2.** In the Cloudflare account that holds openengtools.com: Storage & databases → R2 →
   *Purchase R2* / *Enable R2*. The checkout asks for a payment method even though the free
   allowance (10 GB-month, 1 M class A, 10 M class B operations) covers Triya. The workflow creates
   the bucket `triya-solid-wasm` itself, in Asia-Pacific (a bucket cannot be moved later).
2. **API token.** Account · Workers Scripts · Edit, Account · Workers R2 Storage · Edit, Account ·
   Account Settings · Read, Zone · Workers Routes · Edit, Zone · Zone · Read; account resources: the
   account that holds the domain; zone resources: *All zones* (or openengtools.com). No IP filter
   (GitHub's runners change address). The template *Edit Cloudflare Workers* works too.
3. **Secret.** GitHub → repository Settings → Secrets and variables → Actions → New repository
   secret: `CLOUDFLARE_API_TOKEN`. That is the only one: the workflow finds the account from the
   domain. (`CLOUDFLARE_ACCOUNT_ID` is read if it exists, and must then be that account.)
4. **Check.** Actions → *Cloudflare setup check* → Run workflow. In seconds, and without deploying,
   it says what is ready and what is still to do (`triya/ci/cloudflare-preflight.py`; read-only
   requests; the token and the account ID are never printed, this repository's logs are public).
5. **Deploy.** Actions → *Triya Cloudflare* → Run workflow (main), about half an hour. Every later
   push to `main` that touches the app deploys by itself.
6. **Always Use HTTPS.** Cloudflare → openengtools.com → SSL/TLS → Edge Certificates → *Always Use
   HTTPS* on. Without it the `http://` address serves the app too, and a browser neither installs it
   nor keeps it offline from there. The live check notes it until it is on.

Done on 26 Dec 2026, except step 6: the site is live since then.

Without the secret a push to `main` builds nothing; a manual run still builds and tests the site and
skips the deploy.

To move the site to another name, change `routes` in `wrangler.toml`, `triya-brand::HOMEPAGE` and
the defaults in `cloudflare-preflight.py` and the workflow's live check; the app itself uses
relative URLs, so the build does not change.

## What a deploy checks

| When | Check | Script |
| --- | --- | --- |
| before the build | token, permissions, R2, the domain and its address | `triya/ci/cloudflare-preflight.py` |
| after the build | offline copy and updates in Chrome; no brand-licensed file | `cargo xtask web-offline-test`, `triya/ci/check-brand-assets.py` |
| after the deploy | the live site serves this build, byte for byte, the wasm as brotli, the manifest, the old `/app/` links | `triya/ci/check-site.py` |
| by hand, for a launch | first visit, install, offline start and a sample in Chrome | `triya/ci/check-site-browser.js` |

The live check compares every file `build.json` lists with its SHA-256, because `sw.js` keeps the
app for offline use only when all of them match. Cloudflare features that rewrite HTML (Web
Analytics' automatic script, email obfuscation) would break that silently; `_headers`
(`triya/apps/triya-web/_headers`) marks the page `no-transform`, which turns them off for it.

### When a deploy fails

| Log says | Cause | Fix |
| --- | --- | --- |
| `Cloudflare: …` in the first minute | the setup check found something missing; the message says what | do what it says, re-run |
| `Authentication error [code: 10000]` | the token lacks a permission | new token (step 2), replace the secret |
| `Please enable R2 through the Cloudflare Dashboard` (10042) | R2 not enabled | step 1, re-run |
| `Live site: … does not serve the build` | the deploy went through but the address does not answer yet, or still answers with an older build | wait a few minutes, then re-run the failed job; if it stays, look at Workers & Pages → triya-solid → Settings → Domains & Routes |
| the same with `Name or service not known`, on the very first deploy to an address | the check looked the address up before its DNS record was visible, and the runner's resolver may keep "no such name" for half an hour (seen on 26 Dec 2026, while the site already answered elsewhere) | nothing: run `check-site.py` from another machine; the next deploy is not affected |
| `Files the offline copy needs: …: HTTP 404` right after a deploy | Cloudflare had not spread a new file everywhere yet (seen on 28 Dec 2026, five seconds after the deploy; the file answered later). The check now asks again for two minutes | run `check-site.py` again; if the file is still missing, re-run the failed job |
| `The build that was deployed: site has …` or `changed on the way` right after a deploy | for some seconds Cloudflare answers from the old and the new build in turn (seen on 31 Dec 2026, 17 seconds after the deploy). The check now asks again for two minutes, for each file, until it is the new build's | run `check-site.py` again |
| `changed on the way`, and it stays | a Cloudflare feature rewrites a file | turn that feature off for the domain; offline use is broken until then |
| Offline/update test: `the worker retires` timed out | known timing flake (~1 run in 8) | re-run failed jobs |

In CI Wrangler replaces a DNS record of the same name without asking; the setup check warns when
there is one.

## Launch day

1. Merge the release candidate; the push to `main` deploys it. Wait for *Triya Cloudflare* to be
   green, the live check included.
2. From any machine with Playwright and Chromium:
   `node triya/ci/check-site-browser.js https://triya-solid.openengtools.com/ /tmp/live`, and look
   at the screenshots.
3. On one real desktop (Chrome or Edge) and one phone: open the site, install it, switch the network
   off, open it again.
4. Only then create the tag (owner's go) and announce. Do not merge app changes to `main` between
   the check and the announcement: every one deploys.

## Undo a deploy

- **At once:** Cloudflare → Workers & Pages → triya-solid → Deployments → the last good version →
  ⋯ → Rollback (or `npx wrangler@4 rollback` in `triya/cloudflare`). It brings back that version's
  files and Worker; its wasm is still in R2 for the three deploys before the current one (below).
  Visitors get the older build at their next launch, exactly like an update.
- **For good:** revert the change on `main`; the push deploys the reverted build. Until then the
  next push to `main` would bring the bad change back.
- **Switch the site off:** Workers & Pages → triya-solid → Settings → Domains & Routes → remove the
  domain. Installed copies keep working offline.

## Old builds in R2

Each deploy uploads one `<name>-<hash>.wasm.br` of about 66 MB. After the deploy the step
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
is far larger (about 270 MB, 66 MB as brotli, on v0.78.0). The workflow uploads it to the R2 bucket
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
mkdir -p site && cp -r dist/triya-web/. site/ && cp triya/apps/triya-web/{_redirects,_headers} site/
for w in site/*.wasm; do brotli -q 11 -o "$w.br" "$w" && rm "$w"; done
cd triya/cloudflare
for f in ../../site/*.br; do npx wrangler@4 r2 object put "triya-solid-wasm/$(basename "$f")" --file "$f" --local; done
rm ../../site/*.br && npx wrangler@4 dev
# in another terminal, from the repository's root:
python3 triya/ci/check-site.py http://localhost:8787/ --build dist/triya-web/build.json
node triya/ci/check-site-browser.js http://localhost:8787/ /tmp/local-site
```

The build needs more than 16 GB of memory (`wasm-bindgen`). On a smaller machine, take the site a
`Triya Cloudflare` run built and tested, for example a pull request's: the artifact
`triya-web-site`, kept for 7 days, holds `site/` and `r2/` (the `.wasm.br`, kept apart because it
goes to the bucket); start from the `cd triya/cloudflare` line with it.

For the Worker alone, `python3 triya/ci/check-site.py --make-stub site r2` writes a tiny stand-in
for the build (pull requests that touch the Worker run it that way).

Checked 2026-10-22 (v0.22, gzip in the static files): through `wrangler dev`, the `.wasm` arrives
as 14.5 MB gzip, unpacks to the exact 43.3 MB build, and vessel A's shell regenerates in Chrome in
7.3 s. Checked 2026-12-01 (v0.53, R2): through `wrangler dev` with a local bucket, the `.wasm`
arrives as 51.2 MB brotli (quality 9 here; CI uses 11, ~45 MB), `Content-Encoding: br`, and unpacks
byte for byte to the build; a missing name is a 404. The first real deploy waits for the icon
replacement and the Cloudflare secrets.
