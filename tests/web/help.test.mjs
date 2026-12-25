// The help and the way to it: node --test tests/web/

import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { beforeEach, test } from 'node:test';
import { button } from './page.mjs';
import { storageOf } from './storage.mjs';

globalThis.localStorage = storageOf();
const VIEWS = new URL('../../web/js/views/', import.meta.url);
const plain = (text) => text.replaceAll('\u00a0', ' ').replaceAll('\\u00a0', ' ');
let copies = 0;
/** The module as a phone has it after it was opened again. */
const opened = () => import(`../../web/js/views/help.js?${copies += 1}`);

beforeEach(() => { globalThis.localStorage = storageOf(); });

test('the help says the words that are on the buttons', async () => {
  const { SECTIONS } = await opened();
  const others = readdirSync(VIEWS).filter((name) => name !== 'help.js')
    .map((name) => plain(readFileSync(new URL(name, VIEWS), 'utf8'))).join('\n');
  const said = SECTIONS.flatMap(([, texts]) => texts).flatMap((text) => [...text.matchAll(/„([^“]+)“/g)].map(([, words]) => words));
  assert.ok(said.length > 20);
  assert.deepEqual(said.filter((words) => !others.includes(words)), []);
});

test('it says where to tap, also before anything is planned', async () => {
  const { SECTIONS } = await opened();
  const of = (title) => SECTIONS.find(([one]) => one === title)[1].join(' ');
  assert.match(of('Host nejí maso'), /ještě nic vybrané není.*„Celá rodina“.*„Bez masa“/);
  // "Doma" is the name of another screen.
  assert.match(of('Nákup'), /klepněte v Nákupu na „Uklidit nákup domů“/);
});

test('each part is short', async () => {
  const { SECTIONS } = await opened();
  for (const [title, texts] of SECTIONS) {
    const sentences = texts.join(' ').split(/[.?!](?:\s|$)/).filter(Boolean);
    assert.ok(sentences.length >= 2 && sentences.length <= 9, `${title}: ${sentences.length}`);
  }
});

test('the parts are closed at first and open with a tap', async () => {
  const { SECTIONS, help } = await opened();
  const page = await help();
  const [title] = SECTIONS[2];
  const opener = button(page, title);
  const content = page.all.find((element) => element.id === opener.getAttribute('aria-controls'));
  assert.equal(content.hidden, true);
  await opener.tap();
  assert.equal(content.hidden, false);
  assert.equal(opener.getAttribute('aria-expanded'), 'true');
});

test('the video never plays by itself and says when it cannot be loaded', async () => {
  const page = await (await opened()).help();
  const player = page.all.find(({ tag }) => tag === 'video');
  assert.equal(player.getAttribute('autoplay'), null);
  assert.equal(player.getAttribute('preload'), 'none');
  assert.equal(player.getAttribute('playsinline'), '');
  let loads = 0;
  player.load = () => { loads += 1; };

  player.listeners.error();
  const again = button(page, 'Zkusit znovu');
  assert.equal(player.hidden, true);
  assert.equal(again.parent.hidden, false);
  await again.tap();
  assert.deepEqual([player.hidden, again.parent.hidden, loads], [false, true, 1]);
});

test('whoever is new is told of the help until it is opened or closed', async () => {
  const { help, helpLine } = await opened();
  assert.ok(helpLine());
  await help();
  assert.equal(helpLine(), null);
  assert.equal((await opened()).helpLine(), null);

  globalThis.localStorage = storageOf();
  const fresh = await opened();
  const line = fresh.helpLine();
  document.body.append(line);
  await line.all.find(({ tag }) => tag === 'button').tap();
  assert.equal(line.isConnected, false);
  assert.equal(fresh.helpLine(), null);
});

test('without a storage nobody is told again and again', async () => {
  globalThis.localStorage = storageOf({ isBroken: true });
  const { help, helpLine } = await opened();
  assert.equal(helpLine(), null);
  assert.ok(await help());
});
