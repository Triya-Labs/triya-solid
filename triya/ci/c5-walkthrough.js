// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//
// Plan-2 C.5 walkthrough: reference vessel A from a template in the Vessel workspace, driven
// over the control channel like a person (clicks, typed values, one paste), with a screenshot
// after every action. The same steps run against the desktop app and the web app:
//
//   desktop: node triya/ci/c5-walkthrough.js desktop <port> <token> <out-dir>
//            (start the app with `--control <port>` and SOLIDCRAFT_CONTROL_TOKEN=<token>)
//   web:     node triya/ci/c5-walkthrough.js web <url> - <out-dir>
//            (a served `trunk build --release` of triya/apps/triya-web; Chromium via Playwright)
//
// The workspace publishes a handle for every control it draws (`triya:…`), which `ui.at` finds.
// An action is one click, one typed value (click, type, Enter) or one paste. The control channel
// can't hand the app a clipboard paste, so the paste is typed into the schedule's paste box: the
// box's button is the one action the desktop and web runs take beyond the headless test
// (triya/crates/triya-ui/tests/phase_c_exit.rs).

const net = require('net');
const fs = require('fs');
const path = require('path');

const [mode, where, token, outDir] = process.argv.slice(2);
if (!mode || !where || !outDir) {
  console.error('usage: c5-walkthrough.js desktop <port> <token> <out> | web <url> - <out>');
  process.exit(2);
}
fs.mkdirSync(outDir, { recursive: true });

let call;
let screenshot;
let page;
let browser;

async function desktop() {
  const sock = net.connect(Number(where), '127.0.0.1');
  await new Promise((ok, fail) => { sock.once('connect', ok); sock.once('error', fail); });
  let buf = '';
  const waiting = new Map();
  sock.on('data', (d) => {
    buf += d.toString();
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 1);
      if (!line.trim()) continue;
      const msg = JSON.parse(line);
      const w = waiting.get(msg.id);
      if (w) { waiting.delete(msg.id); w(msg); }
    }
  });
  let id = 0;
  let first = true;
  call = (method, params = {}) => new Promise((ok, fail) => {
    id += 1;
    const req = { id, method, params };
    if (first) { req.token = token; first = false; }
    waiting.set(id, (msg) => (msg.error ? fail(new Error(`${method}: ${JSON.stringify(msg.error)}`)) : ok(msg.result)));
    sock.write(JSON.stringify(req) + '\n');
  });
  screenshot = (file) => call('ui.screenshot', { path: file });
  return () => sock.end();
}

async function web() {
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
  screenshot = (file) => page.screenshot({ path: file });
  return () => browser.close();
}

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const actions = [];
const shots = [];
let shot = 0;
let lostClicks = 0;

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

async function snap(label) {
  shot += 1;
  const file = path.join(outDir, `${String(shot).padStart(2, '0')}-${label.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}.png`);
  await screenshot(file);
  shots.push({ file: path.basename(file), label, action: actions.length });
  return file;
}

async function frames(ms = 400) { await sleep(ms); }

async function act(label, f) {
  actions.push(label);
  console.log(`${String(actions.length).padStart(2)}. ${label}`);
  await f();
  await frames();
  await snap(label);
}

async function click(handle, label, extra = {}) {
  await act(label, async () => { const p = await at(handle); await call('ui.click', { x: p.x, y: p.y, ...extra }); });
}

async function clickAt(p, label) {
  await act(label, async () => { await call('ui.click', { x: p.x, y: p.y }); });
}

async function typeIn(suffix, text, label) {
  // The inspector may still show the element before this one: take the field once it can be clicked.
  let name;
  for (let i = 0; i < 100; i += 1) {
    name = (await handles('triya:field:')).find((n) => n.endsWith(suffix));
    if (name && (await call('ui.at', { handle: name }).then(() => true, () => false))) break;
    name = undefined;
    await sleep(200);
  }
  if (!name) throw new Error(`no field *${suffix} among ${(await handles('triya:field:')).join(', ')}`);
  await act(label, async () => {
    // The field has the keyboard once it publishes `triya:typing:<key>`. A click made just as a
    // regeneration takes the page can get lost: like a person, click again when nothing happens
    // (counted: a page that stays responsive needs none).
    const key = name.slice('triya:field:'.length);
    const typing = async () => (await handles(`triya:typing:${key}`)).length > 0;
    for (let tries = 0; ; tries += 1) {
      const p = await at(name);
      await call('ui.click', { x: p.x, y: p.y });
      await frames(150);
      for (let i = 0; i < 30 && !(await typing()); i += 1) await frames(100);
      if (await typing()) break;
      if (tries >= 5) throw new Error(`${label}: the field ${key} did not take the keyboard`);
      lostClicks += 1;
      console.log(`    the click on ${key} was lost: again`);
    }
    await call('ui.key', { key: 'A', cmd: true });
    await call('ui.text', { text });
    await call('ui.key', { key: 'Enter' });
  });
}

async function idle(limitS = 900) {
  const t0 = Date.now();
  await frames(600);
  for (;;) {
    if ((await handles('triya:idle')).length) return (Date.now() - t0) / 1000;
    if (Date.now() - t0 > limitS * 1000) throw new Error('the regeneration did not finish');
    await sleep(500);
  }
}

async function exec(command, params = {}) {
  return call('engine.execute', { command, params });
}

async function stations() {
  const r = await exec('vessel.inspect', {});
  return r.stations || (r.result && r.result.stations);
}

// A screen point where the body is at (radius, azimuth) on element `host` (0° = +Y, clockwise
// from above), found with `ui.pick` around the projection of a first guess. The whole vessel is in
// view, so a pixel is up to 30 mm.
async function onSurface(host, guess, want) {
  const g = await call('ui.worldToScreen', { points: [guess] });
  const c = (g.points || g)[0];
  const pixels = [];
  for (let dy = -60; dy <= 60; dy += 1) for (let dx = -60; dx <= 60; dx += 1) pixels.push([c[0] + dx, c[1] + dy]);
  // `ui.pick` takes at most 1024 pixels a call.
  const list = [];
  for (let i = 0; i < pixels.length; i += 1000) {
    const r = await call('ui.pick', { pixels: pixels.slice(i, i + 1000), frame: 'window', edges: false });
    list.push(...(r.hits || r));
  }
  let best = [Infinity, null];
  list.forEach((p, i) => {
    if (!p || !p.point) return;
    const q = p.point;
    const [x, y, z] = Array.isArray(q) ? q : [q.x, q.y, q.z];
    const err = want(x, y, z);
    if (err < best[0]) best = [err, { x: pixels[i][0], y: pixels[i][1] }];
  });
  if (!best[1] || best[0] > 40) throw new Error(`${host}: no point near the target (best ${best[0]})`);
  return best[1];
}

const azimuth = (x, y) => ((Math.atan2(x, y) * 180) / Math.PI + 360) % 360;
const angErr = (a, b) => Math.abs(((a - b + 540) % 360) - 180);

(async () => {
  const close = mode === 'desktop' ? await desktop() : await web();
  await call('ui.set', { dark: false }).catch(() => {});
  await frames(1500);
  // The web app opens on its Start page: back to the empty design it made (setup, like
  // launching the app; not counted).
  if (mode === 'web') {
    await call('ui.key', { key: 'Escape' });
    await frames(800);
  }
  await snap('start');

  await click('tab:VESSEL', 'VESSEL tab');
  await click('triya:templates', 'Templates…');
  await act('diameter 1600', async () => {
    const p = await at('triya:gallery:diameter');
    await call('ui.click', { x: p.x, y: p.y });
    await call('ui.text', { text: '1600' });
  });
  await click('dialog:ok', 'Create');
  await idle();
  await snap('template regenerated');

  await click('triya:quick:cylinder', '+ Cylinder');
  await typeIn('/length_mm', '2500', 'course length 2500');
  await click('triya:quick:cone', '+ Cone');
  await typeIn('/cone_hi', '2200', 'cone upper end 2200');
  await click('triya:quick:cylinder', '+ Cylinder');
  await typeIn('/length_mm', '2000', 'upper course length 2000');
  let st = await stations();
  const top = st[st.length - 1].id;
  const skirt = st[0].id;
  await click(`triya:tree:${top}`, 'select the top head');
  await click('triya:quick:head:asme_fd', '+ F&D Head');
  await click(`triya:tree:${skirt}`, 'select the skirt');
  await typeIn('/height_mm', '2500', 'skirt height 2500');
  const stackS = await idle();
  await snap('stack regenerated');

  st = await stations();
  const head = st.find((s) => s.id === top);
  const upper = st[st.length - 2];
  await click('triya:place:manway', 'Place Manway');
  const m = await onSurface(top, [0, -600, (head.z_from + head.z_to) / 2], (x, y) => Math.abs(Math.hypot(x, y) - 600) + 10 * angErr(azimuth(x, y), 180));
  await clickAt(m, 'click the top head');
  await idle();
  await click('triya:place:lifting_lug', 'Place Lug');
  const rOut = upper.r_from + upper.thickness;
  const zl = upper.z_from + 1000;
  const l = await onSurface(upper.id, [rOut, 0, zl], (x, y, z) => Math.abs(z - zl) + 10 * angErr(azimuth(x, y), 90));
  await clickAt(l, 'click the upper course');
  await idle();
  const lug = (await handles('triya:tree:L')).map((n) => n.slice('triya:tree:'.length)).find((id) => /^L\d+$/.test(id));
  await act('Mirror (open the menu)', async () => {
    const p = await at(`triya:tree:${lug}`);
    await call('ui.click', { x: p.x, y: p.y, button: 'right' });
  });
  await click('triya:menu:mirror', 'Mirror');
  await idle();

  await click('triya:page:schedule', 'Schedule page');
  await click('triya:schedule:paste', 'Paste from a spreadsheet…');
  const table = [
    'Nozzle\tSize\tRating\tElevation\tOrientation\tRadius\tService',
    'N1\t6\t150\t600\t0\t\tInlet',
    'N2\t3\t300\t4500\t90\t\tVapour out',
    'N3\t2\t150\t3840\t135\t\tLevel',
    'N4\t2\t300\t2200\t225\t\tTemperature',
    'N5\t2\t150\t-400\t270\t400\tDrain',
    'M1\t24\t150\t\t\t\tManway',
  ].join('\n');
  await act('paste the nozzle table (Ctrl+V)', async () => {
    const p = await at('triya:schedule:paste_box');
    await call('ui.click', { x: p.x, y: p.y });
    await call('ui.text', { text: table });
  });
  await click('triya:schedule:apply', 'Add to the vessel');
  const finalS = await idle();
  await click('triya:page:inspector', 'look: the inspector', {});
  actions.pop();
  await snap('vessel A done');

  const doc = await exec('vessel.inspect', {});
  // Vessel A's stack (reference/vessel-a.json): where each station starts, and its diameters.
  const want = [[-2500, 1604], [-400, 1600], [40, 1600], [3040, 1600], [5540, 1600, 2200], [6340, 2200], [8340, 2200]];
  const got = (doc.stations || []).map((s) => [Math.round(s.z_from), Math.round(2 * s.r_from), Math.round(2 * s.r_to)]);
  const stackOk = got.length === want.length && want.every((w, i) => w[0] === got[i][0] && w[1] === got[i][1] && (w[2] || w[1]) === got[i][2]);
  // The schedule: mark → [elevation or head radius, angle].
  const marks = { N1: 600, N2: 4500, N3: 3840, N4: 2200, N5: 0, M1: 0 };
  const angles = { N1: 0, N2: 90, N3: 135, N4: 225, N5: 270, M1: 180 };
  const atts = (doc.doc && doc.doc.attachments) || [];
  const schedOk = Object.keys(marks).every((m) => {
    const a = atts.find((x) => (x.mark || x.id) === m);
    return a && Math.abs(a.angle_deg - angles[m]) < 1e-6 && Math.abs(((a.axial && a.axial.mm) || 0) - marks[m]) <= 25;
  });
  const lugs = atts.filter((a) => (a.kind === 'lifting_lug' || (a.kind && a.kind.type === 'lifting_lug'))).map((a) => a.angle_deg).sort((x, y) => x - y);
  const ok = stackOk && schedOk && JSON.stringify(lugs) === '[90,270]';
  console.log(`vessel A: stack ${stackOk ? 'ok' : `WRONG ${JSON.stringify(got)}`}, schedule ${schedOk ? 'ok' : 'WRONG'}, lugs ${JSON.stringify(lugs)}`);
  fs.writeFileSync(path.join(outDir, 'result.json'), JSON.stringify({ ok, actions, shots, lost_clicks: lostClicks, stack_regen_s: stackS, final_regen_s: finalS, inspect: doc }, null, 2));
  console.log(`C.5 ${mode}: ${actions.length} actions, ${lostClicks} lost clicks, final regenerate ${finalS.toFixed(1)} s`);
  await close();
  if (actions.length > 25 || !ok) process.exit(1);
})().catch(async (e) => {
  console.error(e);
  try { await snap('failure'); } catch (_) { /* none */ }
  process.exit(1);
});
