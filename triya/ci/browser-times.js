// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//
// The browser times in triya/docs/limitations.md, measured the same way for every release:
//
//   node triya/ci/browser-times.js <url of a served release build of triya/apps/triya-web> [scenario…]
//
// Each scenario opens a fresh page, so it starts from the browser's own copy like a second visit.
// Prints one line a time and exits 1 when one can't be measured. Run it on an idle machine.

const SCENARIOS = {
  start: { query: 'welcome=0' },
  'vessel-a-shell': { query: 'sample=vessel-a&shell&regenerate' },
  'vessel-a-separate': { query: 'sample=vessel-a&regenerate', moved: true, drawing: true },
  'vessel-a-joined': { query: 'sample=vessel-a&regenerate&join', moved: true },
  'hx-aes-separate': { query: 'sample=hx-aes&regenerate', drawing: true },
  'hx-aes-joined': { query: 'sample=hx-aes&regenerate&join' },
};

const [where, ...only] = process.argv.slice(2);
if (!where || only.some((s) => !SCENARIOS[s])) {
  console.error(`usage: browser-times.js <url> [${Object.keys(SCENARIOS).join('|')}…]`);
  process.exit(2);
}

const LIMIT_MS = 600000;
let failed = 0;
const say = (name, what) => console.log(`${name}: ${what}`);

async function measure(browser, name, { query, moved, drawing }) {
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  const url = new URL(where);
  url.search = query;
  const from = Date.now();
  await page.goto(url.href, { waitUntil: 'load', timeout: LIMIT_MS });
  await page.waitForFunction(() => window.solidcraft && window.solidcraft.request, null, { timeout: LIMIT_MS });
  const call = (method, params = {}) => page.evaluate(([m, p]) => window.solidcraft.request(m, p), [method, params]);
  await call('ui.inspect');
  say(name, `ready ${((Date.now() - from) / 1000).toFixed(1)} s after the address was opened`);

  // The app's own words, which a person reads in the status bar and on the toolbar:
  // "Regenerated in 19.8 s · 19 parts rebuilt · 5 warnings".
  const status = async () => { const r = await call('ui.inspect'); return ((r.result || r).status || {}).text || ''; };
  const regenerated = async (label, before) => {
    for (const t0 = Date.now(); Date.now() - t0 < LIMIT_MS; await new Promise((ok) => setTimeout(ok, 250))) {
      const text = await status();
      if (text.startsWith('Regenerated in ') && text !== before) return say(name, `${label}${text}`);
    }
    failed += 1;
    return say(name, `${label}not regenerated: ${await status()}`);
  };
  if (query.includes('regenerate')) await regenerated('', '');
  if (moved) {
    const before = await status();
    await call('engine.execute', { command: 'vessel.move', params: { ids: 'N1', by: { axial_mm: 100 } } });
    await call('engine.execute', { command: 'vessel.regenerate.start', params: {} });
    await regenerated('N1 moved: ', before);
  }
  if (drawing) {
    const t0 = Date.now();
    const r = await call('engine.execute', { command: 'vessel.ga.generate', params: {} }).then(() => 'ok', String);
    say(name, r === 'ok' ? `drawing set generated in ${((Date.now() - t0) / 1000).toFixed(1)} s` : `drawing set failed: ${r}`);
    if (r !== 'ok') failed += 1;
  }
  await page.close();
}

(async () => {
  const { chromium } = require('playwright');
  const browser = await chromium.launch({ args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  for (const name of only.length ? only : Object.keys(SCENARIOS)) await measure(browser, name, SCENARIOS[name]);
  await browser.close();
  process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
