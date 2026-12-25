// Makes the video of the help, web/video/help.mp4, and its picture help.jpg:
//
//   cargo build --release
//   PLAYWRIGHT=.../node_modules/playwright-core node tools/video/record.mjs
//
// It starts the server with an empty database and the invented dinners of plates.mjs, on
// a day that is always the same, uses the app as a couple would and draws every frame
// itself: the screen as it is, a caption over it and a finger where somebody taps. Needs
// WebKit of that Playwright, ffmpeg with libx264 and cc. MENU_BIN is another binary and
// VIDEO_PORT another port.

import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { MEALS, plate } from './plates.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '../..');
const TARGET = join(ROOT, 'web/video');
const { PLAYWRIGHT, MENU_BIN = join(ROOT, 'target/release/menu'), VIDEO_PORT = '8290' } = process.env;
if (!PLAYWRIGHT) throw new Error('PLAYWRIGHT has to be the directory of playwright-core.');
const { webkit } = createRequire(join(PLAYWRIGHT, 'package.json'))(PLAYWRIGHT);

/** A Monday afternoon in winter, in Prague. */
const NOW = Date.UTC(2027, 0, 11, 16, 0);
const OFFSET = Math.round((NOW - Date.now()) / 1000);
const PASSWORD = 'jen-pro-video';
const ADDRESS = `http://127.0.0.1:${VIDEO_PORT}`;
const MOST_BYTES = 2_000_000;

/** The phone, and the stage it stands on, in CSS pixels; a frame has twice as many. */
const PHONE = { width: 402, height: 714 };
const STAGE = { width: 400, height: 790 };
/** How wide the phone is on the stage. */
const SHOWN = 368;
const FPS = 30;

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// ── the server ───────────────────────────────────────────────────────────

const work = mkdtempSync(join(tmpdir(), 'menu-video-'));
const isMac = process.platform === 'darwin';
const clock = join(work, isMac ? 'clock.dylib' : 'clock.so');
execFileSync('cc', [isMac ? '-dynamiclib' : '-shared', '-fPIC', '-O1', '-o', clock, join(HERE, 'clock.c')]);
const server = spawn(MENU_BIN, {
  stdio: ['ignore', 'ignore', 'inherit'],
  env: {
    [isMac ? 'DYLD_INSERT_LIBRARIES' : 'LD_PRELOAD']: clock, VIDEO_CLOCK: String(OFFSET),
    MENU_LISTEN: `127.0.0.1:${VIDEO_PORT}`, MENU_DB: join(work, 'menu.sqlite'), MENU_PASSWORD: PASSWORD,
  },
});
process.on('exit', () => {
  server.kill();
  rmSync(work, { recursive: true, force: true });
});

let cookie = '';
async function call(method, path, body) {
  const isJson = !(body instanceof Uint8Array);
  const answer = await fetch(`${ADDRESS}/api${path}`, {
    method,
    headers: { cookie, ...(isJson && { 'Content-Type': 'application/json' }) },
    body: isJson ? JSON.stringify(body) : body,
  });
  const text = await answer.text();
  if (!answer.ok) throw new Error(`${method} ${path}: ${answer.status} ${text}`);
  cookie = answer.headers.get('set-cookie')?.split(';')[0] ?? cookie;
  return text ? JSON.parse(text) : null;
}
for (let tries = 0; ; tries += 1) {
  const isUp = await fetch(`${ADDRESS}/healthz`).then(({ ok }) => ok, () => false);
  if (isUp) break;
  if (tries > 100) throw new Error('The server did not start.');
  await pause(50);
}

const browser = await webkit.launch();
const studio = await browser.newPage();
async function picture(svg, width) {
  await studio.setViewportSize({ width, height: width * 0.75 });
  await studio.setContent(`<body style="margin:0"><img style="display:block;width:100%" src="data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}">`);
  await studio.waitForFunction(() => document.images[0].complete);
  return studio.screenshot({ type: 'jpeg', quality: 82 });
}
await call('POST', '/login', { password: PASSWORD });
await call('PUT', '/settings', { adults: 2, children: 0, child_eats_whole: false });
for (const [index, { name, minutes, ingredients, steps, ...look }] of MEALS.entries()) {
  const { id } = await call('POST', '/meals', {
    name, minutes, servings: 4, kids_eat: true, ingredients: ingredients.join('\n'), steps: steps.join('\n'),
  });
  const svg = plate(look, index);
  const [small, large] = [await picture(svg, 240), await picture(svg, 1200)];
  await call('PUT', `/meals/${id}/photo?shown=none&thumb=${small.length}`, new Uint8Array(Buffer.concat([small, large])));
}
const { missing } = await call('GET', '/staples');
await call('POST', '/staples', { names: missing, asked: missing });

// ── the phone ────────────────────────────────────────────────────────────

const context = await browser.newContext({
  viewport: PHONE,
  deviceScaleFactor: (SHOWN * 2) / PHONE.width,
  isMobile: true,
  hasTouch: true,
  locale: 'cs-CZ',
  timezoneId: 'Europe/Prague',
  colorScheme: 'light',
  reducedMotion: 'reduce',
});
await context.addInitScript((offset) => {
  const Real = Date;
  globalThis.Date = class extends Real {
    constructor(...parts) { super(...(parts.length ? parts : [Real.now() + offset])); }
    static now() { return Real.now() + offset; }
  };
  localStorage.setItem('menu-help', 'known');
}, OFFSET * 1000);
const phone = await context.newPage();
phone.setDefaultTimeout(5000);

const button = (name) => phone.locator('button, a')
  .filter({ hasText: new RegExp(`^${name.replaceAll(' ', '\\s')}$`) }).filter({ visible: true }).last();
const settled = async (ms = 500) => {
  await phone.waitForLoadState('networkidle');
  await pause(ms);
};

// ── the film ─────────────────────────────────────────────────────────────

/** Screens by number, and what is on the stage in each frame. */
const screens = [];
const film = [];
let caption = '';
let before = '';
/** How far the change of the caption is. */
let written = 1;
let on = null;

const look = async () => {
  screens.push(`data:image/png;base64,${(await phone.screenshot()).toString('base64')}`);
  return screens.length - 1;
};
const frame = (state) => {
  written = Math.min(1, written + 1 / 8);
  film.push({ screen: on, under: null, mix: 1, finger: null, caption, before, written, ...state });
};
const say = (text) => {
  [before, caption, written] = [caption, text, 0];
};
const hold = (seconds) => {
  for (let count = Math.round(seconds * FPS); count > 0; count -= 1) frame({});
};
/** The screen as it is now comes over the one before. */
const show = async (frames = 7) => {
  const under = on;
  on = await look();
  for (let count = 1; count <= frames; count += 1) frame({ under, mix: count / frames });
};
const easy = (part) => part * part * (3 - 2 * part);

/** A finger comes to the element, presses it, and the app does what it does. */
async function tap(target, { slow = 1, after = 500 } = {}) {
  const box = await target.boundingBox();
  const [x, y] = [box.x + Math.min(box.width / 2, 150), box.y + box.height / 2];
  const comes = Math.round(12 * slow);
  for (let count = 1; count <= comes; count += 1) {
    const part = easy(count / comes);
    frame({ finger: { x: x + (1 - part) * 50, y: y + (1 - part) * 90, seen: part, press: 0 } });
  }
  for (const press of [0.5, 1, 1, 0.5]) frame({ finger: { x, y, seen: 1, press } });
  await target.tap();
  await settled(after);
  await show();
}
/** Scrolls as a finger would. */
async function scroll(by, frames = 24) {
  const from = await phone.evaluate(() => scrollY);
  for (let count = 1; count <= frames; count += 1) {
    await phone.evaluate((y) => scrollTo(0, y), Math.round(from + by * easy(count / frames)));
    on = await look();
    frame({});
  }
}

await phone.goto(ADDRESS);
await phone.fill('input[type=password]', PASSWORD);
await phone.keyboard.press('Enter');
await phone.locator('.trio').waitFor();
await settled();

on = await look();
caption = 'Co dnes k večeři?';
hold(1.8);
/** The frame that stands for the video before it plays. */
const poster = film.length - 1;
say('Tři nápady.\nKlepnutím vyberete.');
hold(1.8);
await tap(phone.locator('.trio > button').nth(1));
say('Vybráno.\nVidí to oba telefony.');
hold(2);

say('A co zbytek týdne?');
await tap(phone.locator('#tabs a').nth(1));
hold(0.5);
await tap(button('Naplánovat týden'));
hold(0.8);
await tap(button('Začít'));
say('Den po dni řeknete „Beru“…');
hold(1.6);
await tap(button('Beru'));
hold(0.9);
say('…nebo „Nemáme chuť“.');
await tap(button('Nemáme chuť'));
hold(1);
say('A tak celý týden.');
while (await button('Beru').count()) await tap(button('Beru'), { slow: 0.6, after: 250 });
say('Uložit týden a je to.');
hold(1.4);
await tap(button('Uložit týden'));
hold(1);

say('Nákup se sepíše sám.');
await tap(button('Nákupní seznam'));
hold(1.2);
await scroll(150);
hold(0.6);
say('Odškrtávat jde\ni bez signálu.');
const rows = phone.locator('.department:not(.basket) .shopping li label');
await tap(rows.nth(3), { after: 250 });
hold(0.3);
await tap(rows.nth(4), { after: 250 });
// The rows go away once no finger is near.
await pause(2200);
await show();
hold(0.9);

say('A vaří se podle receptu,\nkrok za krokem.');
await tap(phone.locator('#tabs a').nth(0));
hold(0.7);
await tap(button('Vařit'));
hold(1.4);
while (await button('Další').count()) {
  await tap(button('Další'));
  hold(1.3);
}
say('Dobrou chuť.');
await tap(button('Hotovo'));
hold(2);

// ── drawing it ───────────────────────────────────────────────────────────

const stage = await browser.newPage({ viewport: STAGE, deviceScaleFactor: 2 });
const scale = SHOWN / PHONE.width;
await stage.setContent(`<style>
  body { margin: 0; overflow: hidden; background: #1f449c; }
  .says { position: absolute; inset: 0 12px auto; height: 100px; display: grid; place-content: center; white-space: pre-line;
    text-align: center; color: #fff; font: 700 27px/1.2 ui-rounded, system-ui, sans-serif; letter-spacing: -0.01em; }
  #phone { position: absolute; left: ${(STAGE.width - SHOWN) / 2}px; top: 104px; width: ${SHOWN}px; height: ${PHONE.height * scale}px;
    overflow: hidden; border-radius: 26px; background: #f2f5f8; box-shadow: 0 10px 30px rgb(4 12 40 / 45%); }
  #phone img { position: absolute; inset: 0; width: 100%; height: 100%; }
  #finger { position: absolute; width: 46px; height: 46px; margin: -23px; border-radius: 50%; box-sizing: border-box;
    background: rgb(23 33 58 / 38%); border: 2px solid rgb(255 255 255 / 85%); }
  [hidden] { display: none; }
  </style><div class="says" id="before"></div><div class="says" id="now"></div>
  <div id="phone"><img id="under"><img id="screen"><div id="finger"></div></div>`);
await stage.evaluate((all) => { globalThis.screens = all; }, screens);
const paint = async (state) => {
  await stage.evaluate(async ({ screen, under, mix, finger, caption: text, before: old, written: part, scale: by }) => {
    const at = (id) => document.getElementById(id);
    const put = async (image, source) => {
      if (image.src === source) return;
      image.src = source;
      await image.decode();
    };
    await put(at('screen'), globalThis.screens[screen]);
    at('under').hidden = under === null;
    if (under !== null) await put(at('under'), globalThis.screens[under]);
    at('screen').style.opacity = mix;
    at('before').textContent = old;
    at('before').style.opacity = Math.max(0, 1 - part * 2);
    at('now').textContent = text;
    at('now').style.opacity = Math.max(0, part * 2 - 1);
    at('finger').hidden = !finger;
    if (finger) {
      Object.assign(at('finger').style, {
        left: `${finger.x * by}px`, top: `${finger.y * by}px`, opacity: finger.seen, transform: `scale(${1 - finger.press * 0.25})`,
      });
    }
  }, { ...state, scale });
  return stage.screenshot();
};

mkdirSync(TARGET, { recursive: true });
const video = join(TARGET, 'help.mp4');
const encoder = spawn('ffmpeg', [
  '-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(FPS), '-c:v', 'png', '-i', '-',
  '-an', '-map_metadata', '-1', '-fflags', '+bitexact', '-flags:v', '+bitexact',
  '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p',
  '-c:v', 'libx264', '-profile:v', 'high', '-preset', 'veryslow', '-crf', '24', '-g', '150',
  '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709',
  // Without the settings of the encoder, which it would write into the picture data.
  '-bsf:v', 'filter_units=remove_types=6', '-movflags', '+faststart', video,
], { stdio: ['pipe', 'inherit', 'inherit'] });
const encoded = once(encoder, 'close');
let last = { key: '', image: null };
for (const [index, state] of film.entries()) {
  const key = JSON.stringify(state);
  if (key !== last.key) last = { key, image: await paint(state) };
  if (!encoder.stdin.write(last.image)) await once(encoder.stdin, 'drain');
  if (index === poster) {
    // Every phone keeps it, so it is smaller than the video.
    execFileSync('ffmpeg', [
      '-y', '-loglevel', 'error', '-f', 'image2pipe', '-c:v', 'png', '-i', '-', '-map_metadata', '-1', '-fflags', '+bitexact',
      '-flags:v', '+bitexact', '-vf', 'scale=600:-2:flags=lanczos', '-q:v', '5', join(TARGET, 'help.jpg'),
    ], { input: last.image });
  }
}
encoder.stdin.end();
const [code] = await encoded;
await browser.close();
if (code !== 0) throw new Error(`ffmpeg ended with ${code}.`);
const [videoBytes, pictureBytes] = ['help.mp4', 'help.jpg'].map((name) => statSync(join(TARGET, name)).size);
console.log(`${(film.length / FPS).toFixed(1)} s, video ${videoBytes} B, picture ${pictureBytes} B`);
if (videoBytes + pictureBytes > MOST_BYTES) throw new Error('Too large for a phone on a slow line.');
process.exit(0);
