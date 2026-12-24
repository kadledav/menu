// The phone and the server with a bad connection between them: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LoginNeeded, Unreachable } from '../../web/js/api.js';
import { shopWith } from '../../web/js/shop.js';
import { storageOf } from './storage.mjs';

const WEEK = '2026-12-28';

/** A server that remembers what it was sent. `lose` drops that many answers. */
function serverOf() {
  const server = { made: [], asked: [], problem: null, lose: 0, nearest: WEEK };
  const page = (week) => ({ monday: week ?? server.nearest, today: '2026-12-24', stamp: server.made.length, items: [], offered: [] });
  const answer = async (make) => {
    await null;
    if (server.problem) throw server.problem;
    const result = make();
    if (server.lose) {
      server.lose -= 1;
      throw new Unreachable();
    }
    return result;
  };
  server.api = {
    get: (path) => answer(() => {
      server.asked.push(path);
      return page(path.split('/')[2]);
    }),
    post: (path, { week, changes }) => answer(() => {
      for (const { id, kind } of changes ?? []) if (!server.made.some((one) => one.id === id)) server.made.push({ id, kind });
      return { refused: [], ...page(week) };
    }),
  };
  return server;
}

let given = 0;
const phone = (server, storage = storageOf()) => shopWith({ storage, api: server.api, newId: () => `id${++given}` });
const kinds = (server) => server.made.map(({ kind }) => kind);
const tick = (key) => ({ kind: 'tick', week: WEEK, key });

test('without a connection changes wait, and go in order once it is back', async () => {
  const server = serverOf();
  const storage = storageOf();
  const shop = phone(server, storage);
  await shop.sync();
  server.problem = new Unreachable();
  shop.change({ kind: 'add', text: 'mléko' });
  shop.change(tick('a'));
  await shop.sync();
  assert.deepEqual([shop.status().problem, shop.status().waiting, server.made.length], ['offline', 2, 0]);
  // The app is closed and opened again.
  const again = phone(server, storage);
  assert.equal(again.known().monday, WEEK);
  assert.equal(again.entries(again.known()).length, 2);
  server.problem = null;
  await again.sync();
  assert.deepEqual(kinds(server), ['add', 'tick']);
  assert.deepEqual([again.status().problem, again.status().waiting], [null, 0]);
});

test('an answer that got lost makes nothing twice', async () => {
  const server = serverOf();
  const shop = phone(server);
  server.lose = 2;
  shop.change(tick('a'));
  await shop.sync();
  await shop.sync();
  assert.equal(shop.status().waiting, 1);
  await shop.sync();
  assert.deepEqual(kinds(server), ['tick']);
  assert.equal(shop.status().waiting, 0);
});

test('a page shown a bit longer still has what was sent meanwhile', async () => {
  const server = serverOf();
  const shop = phone(server);
  await shop.sync();
  const shown = shop.known();
  shop.change(tick('a'));
  await shop.sync();
  assert.deepEqual(shop.entries(shown).map(({ change }) => change.key), ['a']);
  assert.deepEqual(shop.entries(shop.known()), []);
});

test('a change made while another one is on the way is sent too', async () => {
  const server = serverOf();
  const shop = phone(server);
  shop.change(tick('a'));
  const first = shop.sync();
  await null;
  shop.change(tick('b'));
  await Promise.all([first, shop.sync()]);
  assert.equal(server.made.length, 2);
  assert.equal(shop.status().waiting, 0);
});

test('more changes than fit in one message', async () => {
  const server = serverOf();
  const shop = phone(server);
  for (let at = 0; at < 120; at += 1) shop.change(tick(`${at}`));
  await shop.sync();
  assert.equal(server.made.length, 120);
});

test('a login is asked for once and nothing is lost by it', async () => {
  const server = serverOf();
  const shop = phone(server);
  server.problem = new LoginNeeded('Přihlas se.');
  shop.change(tick('a'));
  await assert.rejects(shop.sync(), LoginNeeded);
  await shop.sync();
  assert.deepEqual([shop.status().problem, shop.status().waiting], ['login', 1]);
  server.problem = null;
  await shop.sync();
  assert.deepEqual(kinds(server), ['tick']);
});

test('the list under the tab does not get old while another week is open', async () => {
  const server = serverOf();
  const shop = phone(server);
  await shop.sync();
  const pages = [];
  shop.watch('2026-12-21', { update: ({ page }) => page && pages.push(page.monday), refused: () => {} });
  shop.change({ ...tick('a'), week: '2026-12-21' });
  await shop.sync();
  assert.deepEqual(pages, ['2026-12-21']);
  assert.equal(shop.known().stamp, 1);
  assert.equal(shop.known().monday, WEEK);
  assert.equal(shop.known('2026-12-21').monday, '2026-12-21');
});

test('nothing is put away before everything is sent, and nothing stays after a logout', async () => {
  const server = serverOf();
  const storage = storageOf();
  const shop = phone(server, storage);
  await shop.sync();
  shop.change(tick('a'));
  server.problem = new Unreachable();
  await assert.rejects(shop.putAway(WEEK, { keys: ['a'], own: [] }), Unreachable);
  await assert.rejects(shop.finish(), Unreachable);
  server.problem = null;
  await shop.putAway(WEEK, { keys: ['a'], own: [] });
  assert.deepEqual(kinds(server), ['tick']);
  await shop.finish();
  shop.forget();
  assert.equal(storage.kept.size, 0);
  assert.equal(shop.known(), null);
});
