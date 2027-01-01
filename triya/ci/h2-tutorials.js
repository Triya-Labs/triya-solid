// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//
// Plan-2 H.2: the screen recordings of tutorials 2 to 4 (triya/docs/tutorials/), driven over
// the control channel of the web app like a person, with a screenshot after every action
// (tutorial 1's recording is triya/ci/c5-walkthrough.js). ffmpeg turns each folder into a video:
//
//   node triya/ci/h2-tutorials.js <url of a served release build of triya/apps/triya-web> <out-dir>
//   for t in 2 3 4; do ffmpeg -framerate 0.8 -pattern_type glob -i "<out>/t$t/*.png" \
//     -vf "scale=1600:-2,format=yuv420p" -c:v libx264 "<out>/tutorial-$t.mp4"; done
//
// Exits 1 when a step fails or a result is not what the tutorial says.

const fs = require('fs');
const path = require('path');

const [where, outDir] = process.argv.slice(2);
if (!where || !outDir) {
  console.error('usage: h2-tutorials.js <url> <out-dir>');
  process.exit(2);
}

let page;
let browser;
let call;
let dir;
let shot = 0;
const log = [];
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

async function start() {
  const { chromium } = require('playwright');
  browser = await chromium.launch({ args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  page.on('console', (m) => { if (/triya|panicked|error/i.test(m.text())) console.log('[page]', m.text()); });
  // No first-visit welcome card over the recording (triya_ui::welcome, beta UX U1).
  const start = new URL(where);
  start.searchParams.set('welcome', '0');
  await page.goto(start.href, { waitUntil: 'load', timeout: 300000 });
  await page.waitForFunction(() => window.solidcraft && window.solidcraft.request, null, { timeout: 600000 });
  call = (method, params = {}) => page.evaluate(([m, p]) => window.solidcraft.request(m, p), [method, params]);
  await call('ui.set', { dark: false }).catch(() => {});
  await sleep(1500);
  await call('ui.key', { key: 'Escape' });
  await sleep(800);
}

function chapter(name) {
  dir = path.join(outDir, name);
  fs.mkdirSync(dir, { recursive: true });
  shot = 0;
}

async function snap(label) {
  shot += 1;
  await page.screenshot({ timeout: 900000, path: path.join(dir, `${String(shot).padStart(2, '0')}-${label.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}.png`) });
}

// Where a control is; a control the next frames still have to draw (a slow machine) is waited for.
async function at(handle) {
  let r;
  for (let i = 0; ; i += 1) {
    try { r = await call('ui.at', { handle }); break; } catch (e) { if (i >= 50) throw e; await sleep(200); }
  }
  if (Array.isArray(r)) return { x: r[0], y: r[1] };
  if (r && typeof r.x === 'number') return r;
  if (r && Array.isArray(r.at)) return { x: r.at[0], y: r.at[1] };
  throw new Error(`no handle ${handle}: ${JSON.stringify(r)}`);
}

async function handles(prefix) {
  const r = await call('ui.handles', { prefix });
  return (r.handles || r || []).map((h) => h.name);
}

async function act(label, f) {
  console.log(`${dir}: ${label}`);
  await f();
  await sleep(500);
  await snap(label);
}

const click = (handle, label, extra = {}) => act(label, async () => { const p = await at(handle); await call('ui.click', { x: p.x, y: p.y, ...extra }); });

// A click that starts a regeneration at once: the screenshot waits for `idle` (taken by the
// caller).
async function press(handle, label) {
  console.log(`${dir}: ${label}`);
  const p = await at(handle);
  await call('ui.click', { x: p.x, y: p.y });
}

async function type(handle, text, label) {
  await act(label, async () => {
    const p = await at(handle);
    await call('ui.click', { x: p.x, y: p.y });
    await sleep(150);
    await call('ui.key', { key: 'A', cmd: true });
    await call('ui.text', { text });
  });
}

async function idle(limitS = 900) {
  const t0 = Date.now();
  await sleep(600);
  for (;;) {
    if ((await handles('triya:idle')).length) return (Date.now() - t0) / 1000;
    if (Date.now() - t0 > limitS * 1000) throw new Error('the regeneration did not finish');
    await sleep(500);
  }
}

const exec = (command, params = {}) => call('engine.execute', { command, params });
const result = (r) => (r && r.result) || r;

(async () => {
  fs.mkdirSync(outDir, { recursive: true });
  await start();

  // Tutorial 2: an exchanger from its designation.
  chapter('t2');
  await click('tab:VESSEL', 'VESSEL tab');
  await snap('the Vessel workspace');
  await click('triya:exchanger', 'Exchanger…');
  await type('triya:gallery:designation', 'AES', 'designation AES');
  await type('triya:gallery:size', '600-4000', 'size 600-4000');
  await click('dialog:ok', 'Create');
  const hxS = await idle();
  await snap(`AES 600-4000 regenerated in ${hxS.toFixed(0)} s`);
  log.push(['AES 600-4000 created and regenerated (envelope, joined nozzles)', hxS]);
  const hx = result(await exec('hx.inspect', {}));
  if (!JSON.stringify(hx).includes('AES')) throw new Error(`hx.inspect: ${JSON.stringify(hx).slice(0, 300)}`);
  await click('triya:page:bundle', 'Bundle page');
  await act('Detail: Outline', async () => { await exec('hx.lod', { level: 'outline', regenerate: false }); });
  await press('triya:regenerate', 'Regenerate');
  const outlineS = await idle();
  await snap(`outline regenerated in ${outlineS.toFixed(0)} s`);
  log.push(['AES 600-4000 at outline', outlineS]);
  // A regeneration that stops with an error is idle too: the tubes must be there.
  const tubes = (result(await exec('inspect.measure', {})).bodies || []).filter((b) => b.name.startsWith('Vessel TB')).length;
  if (tubes < 10) throw new Error(`Detail: Outline built ${tubes} tube bodies`);
  const pull = result(await exec('hx.pull', { steps: 2 }));
  await snap('hx.pull');
  if (!pull || pull.clear !== true) throw new Error(`hx.pull: ${JSON.stringify(pull).slice(0, 300)}`);
  await click('triya:page:json', 'JSON page: the exchanger block');

  // Tutorial 3: drawings, weights and exports, on sample vessel A.
  chapter('t3');
  await click('triya:samples', 'Samples…');
  await click('triya:gallery:vessel-a', 'Process vessel on a skirt');
  await click('dialog:ok', 'Open');
  const aS = await idle();
  await snap(`vessel A regenerated in ${aS.toFixed(0)} s`);
  log.push(['sample vessel-a opened and regenerated (auto)', aS]);
  await click('triya:page:drawing', 'Drawing page');
  await press('triya:drawing:generate', 'Generate');
  // The card "Making the drawing set…" comes first and the work a few frames later, so the
  // workspace is idle in between: wait for the set itself.
  const gaFrom = Date.now();
  while (!JSON.stringify(result(await exec('drawing.list', {}))).includes('GA')) {
    if (Date.now() - gaFrom > 300000) throw new Error('Generate made no drawing set');
    await sleep(500);
  }
  await idle();
  const gaS = (Date.now() - gaFrom) / 1000;
  await snap(`drawing set generated in ${gaS.toFixed(0)} s`);
  log.push(['vessel A drawing set generated', gaS]);
  await click('ribbon:workspace', 'Workspace menu');
  await click('workspace:menu:drawing', 'the set in the Drawing workspace');
  await click('ribbon:workspace', 'Workspace menu');
  await click('workspace:menu:design', 'back to Design');
  await click('tab:VESSEL', 'back to the VESSEL tab');
  await click('triya:tables', 'Tables menu');
  await click('triya:tables:weights', 'Weights and CoG');
  await click('triya:export_bom', 'Export menu');
  await call('ui.key', { key: 'Escape' });

  // Tutorial 4: the sample library.
  chapter('t4');
  await click('triya:samples', 'Samples…');
  for (const id of ['column', 'jacketed-reactor']) {
    await click(`triya:gallery:${id}`, `sample ${id}`);
  }
  // The exchangers are below the vessels: scroll the gallery down to them.
  await act('scroll to the exchangers', async () => {
    const p = await at('triya:gallery:jacketed-reactor');
    await call('ui.scroll', { x: p.x, y: p.y, delta: -1600 });
  });
  for (const id of ['hx-beu', 'hx-akt']) {
    await click(`triya:gallery:${id}`, `sample ${id}`);
  }
  await click('dialog:ok', 'Open');
  const akt = await idle();
  await snap(`AKT kettle regenerated in ${akt.toFixed(0)} s`);
  log.push(['sample hx-akt opened and regenerated (auto)', akt]);

  fs.writeFileSync(path.join(outDir, 'times.json'), JSON.stringify(log, null, 2));
  console.log(log.map(([w, s]) => `${w}: ${s.toFixed(1)} s`).join('\n'));
  await browser.close();
})().catch(async (e) => {
  console.error(e);
  try { await snap('failure'); } catch (_) { /* none */ }
  try { await browser.close(); } catch (_) { /* none */ }
  process.exit(1);
});
