<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Hosting the web app on Cloudflare

The workflow `.github/workflows/triya-cloudflare.yml` builds the web app on every push to `main`
(and on demand from the Actions tab) and deploys it to Cloudflare Workers:

- `https://triya-cad-3d.<your-subdomain>.workers.dev/` — landing page
- `https://triya-cad-3d.<your-subdomain>.workers.dev/app/` — the app (`?vessel=a` opens vessel A)

It is the web app's only deploy: the GitHub Pages workflow was retired on 5 Dec 2026. The same
workflow builds and tests the site (no deploy) on pull requests that touch the web shell, the
offline test or the icons, or carry the `full-ci` label, and checks the Worker on pull requests
that touch `triya/cloudflare/`. A newer push to `main` cancels a deploy still running.

## One-time setup (owner)

A step-by-step version, written for someone new to Cloudflare,
is the guide [Deploy Triya CAD 3D to Cloudflare](https://claude.ai/artifact/C3pyuSiWdnYozg652nePzQ).
In short:

1. **Account and subdomain.** Create a Cloudflare account (the free plan is enough). Open
   Compute (Workers) → Workers & Pages and pick the account's **workers.dev subdomain** (or
   *Change* next to *Your subdomain*). The first deploy from CI fails without one: Wrangler would
   ask for it interactively.
2. **R2.** Storage & databases → R2 → *Purchase R2* / *Enable R2*. The checkout asks for a payment
   method even though the free allowance (10 GB-month, 1 M class A, 10 M class B operations)
   covers Triya. The workflow creates the bucket `triya-cad-3d-wasm` itself.
3. **API token.** My Profile → API Tokens → Create Token → template **Edit Cloudflare Workers**.
   It must include Account · Workers Scripts · Edit, Account · Workers R2 Storage · Edit,
   Account · Account Settings · Read, User · Memberships · Read and User · User Details · Read
   (add any that is missing). Account resources: your account; zone resources: *All zones*. No IP
   filter (GitHub's runners change address).
4. **Account ID.** Workers & Pages → *Account details* → copy *Account ID* (or Ctrl + K →
   "Copy account ID").
5. **Secrets.** GitHub → repository Settings → Secrets and variables → Actions → New repository
   secret: `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`.
6. **Deploy.** Actions → Triya Cloudflare → Run workflow (main). About 40 minutes; the steps
   *Upload the wasm to R2* and *Deploy* must be green (skipped means the secrets were not seen).
   The Deploy step's log ends with the address. Every later push to `main` that touches the app
   deploys again.

Custom domain (optional, the domain's DNS must be on Cloudflare): Workers & Pages →
triya-cad-3d → Settings → Domains & Routes → Add → Custom domain, e.g. `cad.openengtools.in`.
The app then lives at `https://cad.openengtools.in/app/`; nothing in the build changes, because
the app uses relative URLs.

Without the two secrets the workflow still builds and tests the site and skips the deploy.

### When a deploy fails

| Log says | Cause | Fix |
| --- | --- | --- |
| `Authentication error [code: 10000]` | token wrong or a permission missing | new token from the template (step 3), replace the secret |
| `Please enable R2 through the Cloudflare Dashboard` (10042) | R2 not enabled | step 2, re-run |
| `register a workers.dev subdomain` | no subdomain yet | step 1, re-run |
| `Could not route to /accounts/…` | wrong account ID | step 4, replace the secret |
| Offline/update test: `the worker retires` timed out | known timing flake (~1 run in 8) | re-run failed jobs |

## Old builds in R2

Each deploy uploads one `<name>-<hash>.wasm.br` of about 45 MB. After the deploy the step
*Delete old builds from R2* (`triya/ci/prune-r2.py`, Cloudflare's REST API, standard-library
Python) keeps the build just deployed and the 3 newest others, and deletes older `.wasm.br`
objects; anything else in the bucket is left alone. It refuses to delete anything when the current
build is not in the listing, and a failure is a warning, never a failed deploy.

## The landing page

`triya/apps/triya-web/landing/index.html` becomes the site root (`/`), with the app under
`/app/`. It is one self-contained HTML file (no script, no web fonts, relative links) with links
straight into the samples (`app/?sample=<id>&regenerate`).

## Why there is a Worker

Cloudflare refuses any static file over 25 MiB, and since SolidCraft v0.53 the app's WebAssembly
is ~181 MiB (43 MiB as brotli, 63 MiB as gzip). The workflow uploads it to the R2 bucket
`triya-cad-3d-wasm` as `<name>.wasm.br` and leaves it out of the static files. Every other file is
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
mkdir -p site/app && cp -r dist/triya-web/. site/app/
for w in site/app/*.wasm; do brotli -q 11 -o "$w.br" "$w" && rm "$w"; done
cd triya/cloudflare
for f in ../../site/app/*.br; do npx wrangler@4 r2 object put "triya-cad-3d-wasm/$(basename "$f")" --file "$f" --local; done
rm ../../site/app/*.br && npx wrangler@4 dev
```

Checked 2026-10-22 (v0.22, gzip in the static files): through `wrangler dev`, the `.wasm` arrives
as 14.5 MB gzip, unpacks to the exact 43.3 MB build, and vessel A's shell regenerates in Chrome in
7.3 s. Checked 2026-12-01 (v0.53, R2): through `wrangler dev` with a local bucket, the `.wasm`
arrives as 51.2 MB brotli (quality 9 here; CI uses 11, ~45 MB), `Content-Encoding: br`, and unpacks
byte for byte to the build; a missing name is a 404. The first real deploy waits for the icon
replacement and the Cloudflare secrets.
