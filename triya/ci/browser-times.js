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
  'vessel-a-separate': { query: 'sample=vessel-a&regenerate&moved', drawing: true },
  'vessel-a-joined': { query: 'sample=vessel-a&regenerate&join&moved' },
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

async function measure(browser, name, { query, drawing }) {
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  // `?sample=…&regenerate` logs what each regeneration took ("triya bench: …").
  const want = (query.includes('regenerate') ? 1 : 0) + (query.includes('moved') ? 1 : 0);
  const lines = [];
  page.on('console', (m) => {
    const at = m.text().indexOf('triya bench: ');
    const line = m.text().slice(at + 13);
    // The console shows a warning twice.
    if (at >= 0 && !lines.includes(line)) lines.push(line);
  });
  const url = new URL(where);
  url.search = query;
  const from = Date.now();
  await page.goto(url.href, { waitUntil: 'load', timeout: LIMIT_MS });
  await page.waitForFunction(() => window.solidcraft && window.solidcraft.request, null, { timeout: LIMIT_MS });
  say(name, `ready ${((Date.now() - from) / 1000).toFixed(1)} s after the address was opened`);
  while (lines.length < want && Date.now() - from < LIMIT_MS) await new Promise((ok) => setTimeout(ok, 250));
  lines.forEach((l) => say(name, l));
  if (lines.length < want || lines.some((l) => /failed/.test(l))) failed += 1;
  if (drawing) {
    const t0 = Date.now();
    const r = await page.evaluate(() => window.solidcraft.request('engine.execute', { command: 'vessel.ga.generate', params: {} }).then(() => 'ok', String));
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
