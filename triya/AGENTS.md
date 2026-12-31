# Triya Solid — autonomous operation protocol

Upstream's `AGENTS.md` applies (coding conventions, lists many PRs add to, format rules). This
file is about *how a session runs* in the Triya fork: one owner (Shubham), one hard deadline
(beta by Sun 8 Nov 2026, window closes Sat 14 Nov 2026), agents doing almost all of the typing.

## 1. Session loop
1. **Orient** (≤ 5 min): read `triya/PROGRESS.md`, locate the current task in `triya/PLAN.md`,
   read its acceptance test, read the ARCHITECTURE section it touches, skim open PRs
   (`gh pr list`) and the `beta-blocker` issues.
2. **Claim the task** in PROGRESS.md (`▶ in progress — <branch> — <date>`), create the branch
   `triya/<phase>-<topic>` from `origin/main`.
3. **Test first**: write the acceptance test from PLAN.md (engine test, golden file, or
   hostile-params entry). Run it; it must fail.
4. **Implement** in `triya/` only. If you touch an upstream file, follow CLAUDE.md §2 (seam).
5. **Verify**: `cargo xtask ci`, Triya tests, whitelist check, and for anything the user sees,
   *look at it* (snapshot PNG or browser screenshot through the control channel). For geometry,
   check the measured volume against the analytic value and export STEP once.
6. **Record**: update PROGRESS.md (task → done, decisions, surprises, measured numbers such as
   regenerate time and wasm size), update ARCHITECTURE.md if a boundary moved, add an ADR if a
   decision was architectural.
7. **Land**: push, open the PR with the template below, wait for CI, `gh pr merge --squash --delete-branch`.
   One task per PR. Push work in progress at least once per session even if unfinished.
8. **Pick the next task**: the first unblocked task in PLAN.md order. Never jump phases unless
   PROGRESS.md says the current phase is done or the task is explicitly parallel-safe (marked ∥).

## 2. Parallel work
Tasks marked ∥ in PLAN.md may run in parallel subagents, each in its own `git worktree` and
branch, each owning disjoint crates (`triya-stdlib` vs `triya-drawing` vs `triya-ui`). A
subagent never edits a seam file; seams are applied by the coordinating session only. The
coordinator merges PRs in PLAN order and resolves `triya/PROGRESS.md` conflicts by hand
(append-only "Log" section makes this rare). A subagent that copies or moves directories must
never replace an existing folder wholesale (`cp -r`/`rsync --delete` onto `triya/` destroyed
the kickoff docs once) — add files, don't replace trees.

## 3. Decisions you make alone (record them, don't ask)
- Internal API shapes inside `triya/` crates, module layout, naming within the conventions.
- Which upstream command sequence implements a vessel element, as long as it is commands only.
- Test tolerances (document the reasoning), default values that come from public references
  (cite the reference in a comment), presets.
- Dependency additions that are `MIT`, `Apache-2.0`, `MIT OR Apache-2.0`, `BSD-2/3`, `Zlib`,
  `Unicode-3.0` or `CC0` **and** build for wasm32 **and** come from crates.io (no git deps);
  record each in PROGRESS.md "Dependencies".
- Deferring a sub-feature to post-beta when it threatens the phase's end date — but record it in
  PROGRESS.md "Deferred" with the reason, and keep the acceptance test as `#[ignore]` with a note.
- Kernel fallbacks per CLAUDE.md §4 (separate body + flag).

## 4. Decisions that wait for the owner (stop, write it up in PROGRESS.md "Owner decisions", continue with something else)
- Anything irreversible outside the repo: creating/deleting GitHub repos, changing repo
  visibility, publishing to a package registry or app store, registering domains, posting
  upstream issues/PRs in the owner's name (draft the text, the owner posts).
- Any upstream edit beyond the seams in PATCHES.md; any new `FeatureKind`, format change or
  kernel change.
- Adding a dependency with a licence not listed in §3 (incl. any GPL/LGPL/AGPL/MPL/SSPL: reject
  outright, do not ask), or a JavaScript dependency.
- Changing the beta scope or the beta date; dropping a DoD item (`docs/beta-dod.md`).
- Product-defining UX choices with no public reference to lean on (e.g. the default angle
  convention) — ship a configurable default, flag it.
- Anything involving money, accounts, credentials or user data.
- Merging `upstream/main` before `triya-v0.1.0-beta` exists.

## 5. When something breaks
- **Kernel failure** (boolean/fillet returns error or wrong volume): do not retry with random
  tweaks. Reproduce with a minimal `triya-cli run` script, save it under
  `triya/crates/triya-vessel/tests/kernel-cases/<name>.json`, apply the fallback, add a test
  that asserts the fallback engages, note it in PROGRESS.md "Kernel cases". Post-beta, these
  become the regression suite for upstream's kernel swap.
- **Upstream CI red on our PR** for reasons unrelated to our change (flaky shards, nightly-only
  tests, newer-clippy lints in upstream code): re-run once; if still red, note the job name in the
  PR and merge on `Triya CI` green only if the failing job is clearly unrelated — otherwise stop
  and record.
- **wasm build breaks**: it is always a Triya dependency pulling std-only features. Fix with
  `default-features = false` or a `cfg(target_arch)` split; never disable the wasm gate.
- **Time**: if a task is at 150 % of its PLAN estimate, stop, write what is done and what is
  left, and propose a cut in PROGRESS.md. The reduced-beta checkpoint (PLAN.md day 15) is the
  fallback scope.

## 6. PR template (copy into the description)
```
Task: PLAN <id> — <title>
Acceptance test: <path::test_name> (fails before / passes after)
Seams touched: none | <file> (PATCHES.md row <n>)
Looked at it: <snapshot path or "n/a (no UI change)">
Measured: regenerate <x> s native / <y> s wasm; volume Δ <z> %; wasm size <n> MB (when relevant)
Deferred / follow-ups: …
```

## 7. PROGRESS.md discipline
- Top block: phase, day number (day 1 = Sat 17 Oct 2026), next task, blockers — ≤ 10 lines.
- Sections: Done (table), In progress, Decisions (dated, one line each), Owner decisions
  (open/closed), Kernel cases, Deferred, Dependencies, Measurements, Log (append-only, dated).
- Never delete history; condense the Log monthly.

## 8. Tone and output
Write to the owner the way an engineer writes to an engineer: numbers, file paths, what changed,
what to look at. No motivational text. If a result is uncertain (an unverified table value, a
tolerance you chose), say so in the PR and in the code comment.

## 9. CI tiers and keeping a branch current
`Triya CI` (`.github/workflows/triya-ci.yml`) runs in two tiers. Rust jobs run on Boat
(`boat-xlarge`, 16 vCPU, 32 GB, billed per second; owner's decision, 2026-12-31;
https://docs.boat.dev/ci); `changes`, `seams` and `gate` run on GitHub's free `ubuntu-24.04`. Each
Rust job ends with a notice of its peak memory and disk (`triya/ci/runner-usage.sh`). If a job runs
out of memory (Boat adds an "Out of memory on Boat" warning to the run), limit its compile jobs
(`CARGO_BUILD_JOBS`). If Boat is down, the repository variable `TRIYA_HEAVY_RUNNER` =
`blacksmith-8vcpu-ubuntu-2404` moves the jobs back without a commit.
- **A Rust job that stays queued or is refused**: Boat runs jobs of a public repository only when
  that is switched on for the GitHub account and both the author and the person who started the run
  are on its list, and `boat-xlarge` needs a plan that includes it. The CI tab of the Boat dashboard
  gives the reason; only the owner can change either.
- **Drafts** run the free jobs only. Open a pull request as a draft, work with local runs, and mark
  it ready once: that starts the fast gate. Every later push runs it again, so push when done.
- **Fast gate** (ready pull requests; a push to main runs `seams` only): `seams` (whitelist, seam
  patches, brand-asset source check, SPDX, illustrative rows) and `triya-crates` (fmt, clippy,
  tests of Triya's crates, the example vessels through the CLI, layers, wasm check). The required
  check is **`Triya CI gate`**; a draft does not report it. A pull request that touches only
  documents (root and `triya/*.md` except `ATTRIBUTION.md`, `triya/docs`, `triya/adr`,
  `triya/prompts`, `triya/cloud`, `screenshots`) skips `triya-crates`. Manual runs on main save the
  rust-cache that pull requests read.
- **Full tier**: one `exits` job (phase 3, B, 4, E1, H.2 samples, E2 on one build), the round trip
  in unmodified upstream, the upstream gates, and the brand check of the built binaries. It blocks
  no merge and runs on ready pull requests labelled `full-ci` and on a manual run. Use it for an
  upstream merge, the release candidate, and a change to a seam, the CLI, the web shell or a phase
  exit's test: add the label while the pull request is still a draft, then mark it ready (one run
  covers both tiers). Otherwise run locally what the fast gate does not cover and your change
  touches (a phase exit test, `triya/ci/upstream-roundtrip.sh`). A manual run on any branch, also a
  draft's: "Run workflow", or
  `gh api -X POST repos/<owner>/<repo>/actions/workflows/triya-ci.yml/dispatches -f ref=<branch>`.
  The weekly run on main is switched off until the beta is out (`schedule` in `triya-ci.yml`).
- **Web app**: `Triya Cloudflare` (`triya-cloudflare.yml`) builds the site, runs the offline test
  and the brand check, and deploys from main (a newer push cancels an older deploy). A push to main
  builds nothing while the Cloudflare secret is missing (`Cloudflare setup check` says what is); a manual run always builds. Ready pull
  requests build it only when they touch the web shell, the offline test or the icons, or carry
  `full-ci`. Each build keeps its tested site for 7 days as the artifact `triya-web-site`, to open
  in a browser (`docs/cloudflare.md`). GitHub Pages is retired.
- **A red full tier on main** belongs to the threads whose PRs merged since the last green one:
  fix it before starting new work.
- **Cost**: every Boat minute is billed. Don't push to a pull request just to re-run CI,
  don't dispatch the full tier when the fast gate and local runs cover the change, and keep
  upstream's workflows disabled (each upstream merge may add new ones, some of them nightly on
  paid runners: check `.github/workflows/` in the merge and leave new ones out).

**Merge `main` into a branch only when there is a real reason**: GitHub reports a conflict, the PR
needs code that landed on main, or the owner asks. A merged PR's arrival on main is not a reason;
each merge of main restarts CI. The fast gate tests the PR merged with main as it was at the push,
and the next full tier run on main checks the combination after the squash merge.
