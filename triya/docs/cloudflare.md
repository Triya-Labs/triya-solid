<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
# Hosting the web app on Cloudflare

The workflow `.github/workflows/triya-cloudflare.yml` builds the web app on every push to `main`
(and on demand from the Actions tab) and deploys it to Cloudflare Workers:

- `https://triya-cad-3d.<your-subdomain>.workers.dev/` — landing page
- `https://triya-cad-3d.<your-subdomain>.workers.dev/app/` — the app (`?vessel=a` opens vessel A)

It runs beside the GitHub Pages workflow; either can be switched off in Settings → Actions.

## One-time setup (owner)

1. Create a Cloudflare account (the free plan is enough).
2. Cloudflare dashboard → R2 → enable R2 (the free tier covers the app: one ~45 MB object per
   build). Then My Profile → API Tokens → Create Token → template **Edit Cloudflare Workers**,
   add the permission **Account · Workers R2 Storage · Edit** → Create. Copy the token.
3. Note the **Account ID** (dashboard → Workers & Pages, right-hand column).
4. GitHub → repository Settings → Secrets and variables → Actions → New repository secret:
   `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`.
5. Actions → Triya Cloudflare → Run workflow. The first deploy creates the R2 bucket
   `triya-cad-3d-wasm` and the Worker `triya-cad-3d`; the log ends with its URL.

Custom domain (optional, the domain's DNS must be on Cloudflare): Workers & Pages →
triya-cad-3d → Settings → Domains & Routes → Add → Custom domain, e.g. `cad.openengtools.in`.
The app then lives at `https://cad.openengtools.in/app/`; nothing in the build changes, because
the app uses relative URLs.

Without the two secrets the workflow still builds and tests the site and skips the deploy.

## Why there is a Worker

Cloudflare refuses any static file over 25 MiB, and since SolidCraft v0.53 the app's WebAssembly
is ~181 MiB (43 MiB as brotli, 63 MiB as gzip). The workflow uploads it to the R2 bucket
`triya-cad-3d-wasm` as `<name>.wasm.br` and leaves it out of the static files. Every other file is
served by Cloudflare directly; a request for `<name>.wasm` matches no file and reaches the Worker
(`triya/cloudflare/src/lib.rs`), which returns the brotli bytes from R2 unchanged with
`Content-Encoding: br`, and the browser unpacks them. (Without the R2 object it falls back to a
`<name>.wasm.gz` among the static files, the v0.22 layout.) The address stays the same, so offline
use and updates through `sw.js` work as on GitHub Pages. Old builds' objects stay in the bucket
(about 45 MB each); delete them in the dashboard now and then.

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
