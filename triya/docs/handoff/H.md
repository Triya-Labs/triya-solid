# Handoff: Phase H (release)

Plan: `triya/PLAN-2.md` §10 H. Thread "Release Triya 2.0 phase H", 4 Dec 2026. Release notes:
`triya/docs/releases/v0.2.0.md`; limitations with numbers: `triya/docs/limitations.md`;
tutorials: `triya/docs/tutorials/`. Decisions and numbers are also in `triya/PROGRESS.md`
(Decisions 2026-12-04 "H …", Measurements).

## What was done
- **H.1 hosting**: a step-by-step Cloudflare guide for the owner (Claude Doc "Deploy Triya CAD
  3D to Cloudflare", linked from `triya/docs/cloudflare.md` "One-time setup"); the deploy now
  deletes old WebAssembly builds from R2 after a successful deploy (`triya/ci/prune-r2.py`, keeps
  the current build and the 3 newest others, never fails the run; `--self-test` runs in the PR
  job); a landing page at the site root (`triya/apps/triya-web/landing/index.html`, no script)
  with links that open samples. Browser timings, sizes and the offline check: PROGRESS
  Measurements "H.1".
- **H.2 samples** (`triya-vessel/src/samples.rs`, `vessel.sample.list`, `vessel.sample.open {id,
  replace?, shell?}`): ten vessels (`vessel-a`, `vessel-b`, `vessel-c`, `column`, `separator`,
  `jacketed-reactor`, `knock-out-drum`, `air-receiver`, `storage-on-lugs`,
  `filter-bolted-cover`) and eight exchangers (`hx-aes`, `hx-bem`, `hx-beu`, `hx-ael`, `hx-aep`,
  `hx-aet`, `hx-aew`, `hx-akt`) as `triya.vessel/1.0` JSON in `triya-vessel/samples/`. The
  generated ones are written by `triya-hx/src/sample_tests.rs::write_samples`
  (`TRIYA_WRITE_SAMPLES=1 … --ignored`), the rest are hand-written; four of them are also
  templates (eight templates now). The web app opens one with `?sample=<id>`
  (`?vessel=a|b|c` still works).
- **Workspace**: the gallery has three pages, **Templates…**, **Exchanger…** (designation, size,
  tag, title → one `hx.new`) and **Samples…** (cards in two sections), on the toolbar, in the
  empty tree and on the keyboard map.
- **H.2 tutorials** `triya/docs/tutorials/01…04` (first vessel, exchanger, drawings and exports,
  samples and scripts) with recordings in project files `screenshots/phase-h/`
  (`triya/ci/c5-walkthrough.js` for 1, `triya/ci/h2-tutorials.js` for 2–4).
- **H.3**: root and `triya/` READMEs rewritten for Triya 2.0; `triya/docs/limitations.md`;
  `drawing.generate_ga` alias removed (breaking, in the release notes); `triya-brand::VERSION`
  0.2.0.

## Exit
- `triya-vessel/tests/model_1_0.rs::every_sample_opens_resolves_and_checks_clean` (fast gate):
  18 samples, schema 1.0, every vessel has ≥ 5 attachments and no clash or error at clearance 0,
  one undo step, `shell` opens without attachments.
- `triya-hx/src/sample_tests.rs::samples_regenerate` (ignored; runs in the "Phase E1 exit … and
  the samples" job of the full tier): all 18 regenerate with every nozzle joined, 1–29 s each in
  the test profile.
- `exchanger_samples_are_what_hx_new_makes` (fast gate): the exchanger samples still equal what
  `hx.new` makes today; rerun `write_samples` when exchanger defaults change.

## Open items
- The tag `triya-v0.2.0` waits for the owner (release gate). Create it with
  `gh api repos/shubhs650/triya-cad-3d/git/refs -f ref=refs/tags/triya-v0.2.0 -f sha=<sha>`.
- Cloudflare: the secrets are the owner's; once the site is live, set `triya-brand::HOMEPAGE`
  and the README links to its address.
- Owner checks still open from earlier phases: time a real 10-nozzle datasheet in the
  workspace; open a GA DXF in a DXF viewer.
