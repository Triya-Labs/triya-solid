// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//
// Does the deployed web app open, install and work offline? Drives headless Chrome like a first
// visitor (triya/docs/cloudflare.md, "Launch day"); triya/ci/check-site.py checks the files.
//
//   node triya/ci/check-site-browser.js <url> <folder for screenshots>
//
// 1. a first visit: the loading screen counts the download up to the start, and the app
//    starts, with the welcome card a new visitor gets;
// 2. the browser would offer to install it (manifest, icons, https or localhost);
// 3. the offline copy is whole;
// 4. offline, the app starts again from that copy;
// 5. back online, a sample vessel opens and its shell regenerates.
// Prints one line a step and exits 1 when one fails.

const fs = require('fs');
const path = require('path');

const [where, outDir] = process.argv.slice(2);
if (!where || !outDir) {
  console.error('usage: check-site-browser.js <url> <out-dir>');
  process.exit(2);
}
fs.mkdirSync(outDir, { recursive: true });
const STARTS_MS = 300000;
const base = new URL(where);
let failed = 0;

function say(ok, what, detail) {
  console.log(`${ok ? 'ok   ' : 'WRONG'} ${what}: ${detail}`);
  if (!ok) failed += 1;
}

const seconds = (from) => `${((Date.now() - from) / 1000).toFixed(1)} s`;
const started = (page) => page.waitForFunction(() => window.solidcraft && window.solidcraft.request, null, { timeout: STARTS_MS });
const call = (page, method, params = {}) => page.evaluate(([m, p]) => window.solidcraft.request(m, p), [method, params]);

async function open(page, url, label) {
  const from = Date.now();
  const reply = await page.goto(url, { waitUntil: 'load', timeout: STARTS_MS });
  await started(page);
  const took = seconds(from);
  await page.waitForTimeout(3000); // the loading mark fades out
  await page.screenshot({ path: path.join(outDir, `${label}.png`), timeout: STARTS_MS });
  return { reply, took };
}

(async () => {
  const { chromium } = require('playwright');
  const proxy = base.protocol === 'https:' && process.env.HTTPS_PROXY ? { server: process.env.HTTPS_PROXY } : undefined;
  const browser = await chromium.launch({ proxy, args: ['--force-device-scale-factor=2', '--window-size=1440,900', '--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  // The real display scale, not Playwright's: an emulated one leaves the canvas at 1x and draws the
  // app twice too big.
  const context = await browser.newContext({ viewport: null });
  const page = await context.newPage();
  const panics = [];
  page.on('console', (m) => { if (/panicked/i.test(m.text())) panics.push(m.text()); });
  page.on('pageerror', (e) => panics.push(String(e)));
  // Every text the loading screen shows, with its time (triya/apps/triya-web/index.html).
  await page.addInitScript(() => {
    window.triyaLoadingTexts = [];
    new MutationObserver(() => {
      const el = document.getElementById('solidcraft_progress_text'), texts = window.triyaLoadingTexts;
      const text = el ? el.textContent : 'gone';
      if (texts.length ? texts[texts.length - 1][1] !== text : el) texts.push([performance.now(), text]);
    }).observe(document, { childList: true, subtree: true, characterData: true });
  });

  try {
    const first = await open(page, base.href, '1-first-visit');
    say(first.reply.status() === 200, 'First visit', `the app started in ${first.took} (title "${await page.title()}")`);

    const texts = await page.evaluate(() => window.triyaLoadingTexts);
    // Megabytes, or a percentage when the server sends no Content-Length: `wrangler dev` packs the
    // file again as gzip for a browser and sends none.
    const counted = texts.map(([, t]) => /^Downloading(?:,)? (\d+)(?: of \d+ MB|%)/.exec(t)).filter(Boolean).map((m) => Number(m[1]));
    const starting = texts.find(([, t]) => t.startsWith('Starting')), gone = texts.find(([, t]) => t === 'gone');
    const grows = counted.length > 2 && counted.every((mb, i) => i === 0 || mb >= counted[i - 1]);
    const when = (entry) => (entry ? `${(entry[0] / 1000).toFixed(1)} s` : 'never');
    say(grows && Boolean(starting) && Boolean(gone), 'Loading screen', `${counted.length} counts, the last "${(texts.filter(([, t]) => t.startsWith('Downloading')).pop() || [0, 'none'])[1]}"; downloaded at ${when(starting)}, app shown at ${when(gone)}`);

    const cdp = await context.newCDPSession(page);
    const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors');
    // Headless Chrome in a private profile always reports in-incognito; it says nothing about the site.
    const errors = installabilityErrors.map((e) => e.errorId).filter((id) => id !== 'in-incognito');
    say(errors.length === 0, 'Install', errors.length ? errors.join(', ') : 'the browser would offer it');

    const from = Date.now();
    // Asked again and again here: waitForFunction takes an async function's promise for a yes.
    let kept = null;
    while (kept === null && Date.now() - from < STARTS_MS) {
      kept = await page.evaluate(async () => {
        const build = await (await fetch('build.json', { cache: 'no-store' })).json();
        const name = `solidcraft-app ${new URL('./', location.href).pathname} ${build.version}`;
        const whole = await caches.match(new URL('build-complete', location.href).href, { cacheName: name });
        return whole && navigator.serviceWorker.controller ? `${build.version}, ${build.files.length} files` : null;
      }).catch(() => null);
      if (kept === null) await page.waitForTimeout(1000);
    }
    say(kept !== null, 'Offline copy', kept === null ? 'never became whole' : `${kept}, whole ${seconds(from)} after the start`);

    await context.setOffline(true);
    const reachable = await page.evaluate(() => fetch(`no-such-file?${Date.now()}`).then(() => true, () => false));
    const offline = await open(page, base.href, '2-offline');
    say(!reachable && offline.reply.fromServiceWorker(), 'Offline start', reachable ? 'the browser was not offline' : `the app started in ${offline.took} from the kept copy`);
    await context.setOffline(false);

    const sample = new URL(base.href);
    sample.searchParams.set('welcome', '0');
    await open(page, sample.href, '3-online-again');
    await call(page, 'ui.key', { key: 'Escape' }); // from the start page to the design
    const at = Date.now();
    await call(page, 'engine.execute', { command: 'vessel.sample.open', params: { id: 'vessel-a', replace: true, shell: true } });
    const made = await call(page, 'engine.execute', { command: 'vessel.regenerate', params: {} });
    const took = seconds(at);
    await call(page, 'engine.execute', { command: 'view.fit', params: {} }).catch(() => {});
    await page.waitForTimeout(3000);
    await page.screenshot({ path: path.join(outDir, '4-sample.png'), timeout: STARTS_MS });
    const parts = ((made && made.result) || made || {}).rebuilt || [];
    say(parts.length === 7, 'Sample vessel', `${parts.length} of the 7 shell parts of vessel A regenerated in ${took}`);
    say(panics.length === 0, 'Errors on the page', panics.length ? panics.slice(0, 3).join(' | ') : 'none');
  } catch (e) {
    say(false, 'Stopped', String(e).split('\n')[0]);
    await page.screenshot({ path: path.join(outDir, 'stopped.png'), timeout: 60000 }).catch(() => {});
  }
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
