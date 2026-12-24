// The phone and the server with a bad connection between them: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LoginNeeded, Unreachable } from '../../web/js/api.js';
import { linesOf } from '../../web/js/lines.js';
import { shopWith } from '../../web/js/shop.js';
import { storageOf } from './storage.mjs';

const WEEK = '2026-12-28';

/** A server that remembers what it was sent. `lose` drops that many answers. */
function serverOf() {
  const server = { made: [], asked: [], problem: null, lose: 0, nearest: WEEK, opened: null, items: {} };
  const page = (week) => ({ monday: week ?? server.nearest, today: '2026-12-24', opened: server.opened, stamp: server.made.length, items: server.items[week ?? server.nearest] ?? [], offered: [], departments: [], not_put_away: [], without_ingredients: [] });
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

test('what became of food that was left is told once there is a connection', async () => {
  const server = serverOf();
  const shop = phone(server);
  await shop.sync();
  server.problem = new Unreachable();
  shop.change({ kind: 'left', key: 'kure', answer: 'frozen' });
  shop.change({ kind: 'left', key: 'kure', answer: 'gone' });
  await shop.sync();
  assert.equal(shop.isWaiting(), true);
  // It is no line of the list.
  assert.deepEqual(linesOf(shop.known(), shop.entries(shop.known())), []);
  server.problem = null;
  await shop.sync();
  assert.deepEqual([kinds(server), shop.isWaiting()], [['left', 'left'], false]);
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

/** A phone whose clock says `day`. */
const phoneOn = (day, server, storage = storageOf()) =>
  shopWith({ storage, api: server.api, newId: () => `id${++given}`, today: () => day });
const silent = { update: () => {}, refused: () => {} };

test('on Monday without a signal the list of the new week opens', async () => {
  const server = serverOf();
  server.nearest = '2026-12-21';
  const storage = storageOf();
  const sunday = phoneOn('2026-12-27', server, storage);
  await sunday.sync();
  // Planned on Sunday, and its list opened from the plan.
  sunday.watch(WEEK, silent);
  await sunday.sync();
  // The older one is looked at once more.
  sunday.watch(undefined, silent);
  sunday.change({ ...tick('a'), week: '2026-12-21' });
  await sunday.sync();
  assert.equal(sunday.known().monday, '2026-12-21');

  server.problem = new Unreachable();
  const monday = phoneOn('2026-12-28', server, storage);
  assert.equal(monday.known().monday, WEEK);
  assert.equal(monday.known().stamp, server.made.length);
  await monday.sync();
  assert.equal(monday.known().monday, WEEK);
  // With nothing for that day the last one is better than none.
  assert.equal(phoneOn('2027-01-04', server, storage).known().monday, '2026-12-21');
});

test('the list opened from the plan is the one under the tab, also without a signal', async () => {
  const server = serverOf();
  server.nearest = '2026-12-21';
  const shop = phoneOn('2026-12-27', server);
  await shop.sync();
  shop.watch(WEEK, silent);
  await shop.sync();
  shop.leave();
  assert.equal(shop.known().monday, '2026-12-21');
  server.problem = new Unreachable();
  shop.open(WEEK, '2026-12-27');
  assert.equal(shop.known().monday, WEEK);
  server.problem = null;
  await shop.sync();
  assert.deepEqual(kinds(server), ['open']);
});

test('a later list under the tab knows what this week still needs', async () => {
  const server = serverOf();
  // The other phone opened the next week from the plan; this one never saw this week.
  const storage = storageOf();
  const shop = phoneOn('2026-12-24', server, storage);
  let told = 0;
  shop.watch(undefined, { update: () => { told += 1; }, refused: () => {} });
  await shop.sync();
  assert.equal(shop.known().monday, WEEK);
  assert.equal(shop.passedBy(shop.known()).monday, '2026-12-21');
  assert.ok(told > 1, 'the screen hears of it');

  // The same from what is kept, and with what waits.
  server.problem = new Unreachable();
  const again = phoneOn('2026-12-24', server, storage);
  again.change({ ...tick('a'), week: '2026-12-21' });
  assert.equal(again.passedBy(again.known()).monday, '2026-12-21');
  assert.equal(again.entries(again.passedBy(again.known())).length, 1);
  // Looking at this week changes nothing for the tab, and says nothing there.
  again.watch('2026-12-21', silent);
  assert.equal(again.known().monday, WEEK);
  assert.equal(again.passedBy(again.known('2026-12-21')), null);
  // On Monday that week is this one.
  assert.equal(phoneOn(WEEK, server, storage).passedBy(again.known()), null);
});

test('a list opened from the plan is under the tab also when this phone never saw it', async () => {
  const server = serverOf();
  server.nearest = '2026-12-21';
  const shop = phoneOn('2026-12-24', server);
  await shop.sync();
  shop.open(WEEK, '2026-12-24');
  shop.watch(WEEK, silent);
  await shop.sync();
  assert.equal(shop.known().monday, WEEK);
  assert.equal(shop.passedBy(shop.known()).monday, '2026-12-21');
});

const THIS = '2026-12-21';
/** Something a dinner needs. */
const rice = {
  key: 'rýže', name: 'rýže', quantity: '300 g', department: 'pantry', need: { g: 300 }, days: ['2026-12-25'], meals: ['Rizoto'],
  for_dinners: true, own: [], already: null, marks: [], at_home: false, bought: false,
};

test('the phone that opened the later list stays with it for the day', async () => {
  const server = serverOf();
  Object.assign(server, { nearest: THIS, items: { [THIS]: [rice] } });
  const storage = storageOf();
  const shop = phoneOn('2026-12-24', server, storage);
  await shop.sync();
  shop.open(WEEK, '2026-12-24');
  shop.watch(WEEK, silent);
  await shop.sync();
  // The tab again, though the server would open this week, which lacks rice.
  shop.watch(undefined, silent);
  await shop.sync();
  assert.equal(shop.known().monday, WEEK);
  assert.equal(shop.passedBy(shop.known()).monday, THIS);
  shop.change({ kind: 'add', text: 'mléko' });
  await shop.sync();
  assert.equal(shop.known().monday, WEEK);
  // Closed and opened without a signal, and on the next day.
  server.problem = new Unreachable();
  assert.equal(phoneOn('2026-12-24', server, storage).known().monday, WEEK);
  assert.equal(phoneOn('2026-12-25', server, storage).known().monday, THIS);
});

test('the other phone stays with this week as long as that lacks something', async () => {
  const server = serverOf();
  Object.assign(server, { nearest: THIS, opened: WEEK, items: { [THIS]: [rice] } });
  const storage = storageOf();
  const shop = phoneOn('2026-12-24', server, storage);
  await shop.sync();
  // It has the later list, too.
  shop.watch(WEEK, silent);
  await shop.sync();
  shop.watch(undefined, silent);
  await shop.sync();
  server.problem = new Unreachable();
  const again = phoneOn('2026-12-24', server, storage);
  assert.equal(again.known().monday, THIS);
  assert.equal(again.laterOpened(again.known()), WEEK);
  assert.equal(again.laterOpened(again.known(WEEK)), null);
  // The last thing is ticked there: it follows, and comes back with the next one.
  const id = again.change({ kind: 'tick', key: 'rýže', week: THIS, name: 'rýže', need: rice.need, days: rice.days });
  assert.ok(id);
  assert.equal(again.known().monday, WEEK);
  again.change({ kind: 'untick', key: 'rýže', week: THIS, marks: [id] });
  assert.equal(again.known().monday, THIS);
  // What was opened yesterday does not count.
  assert.equal(phoneOn('2026-12-25', server, storage).laterOpened(again.known()), null);
});

test('another week that is only looked at says nothing about this one', async () => {
  const server = serverOf();
  server.nearest = '2026-12-21';
  const shop = phoneOn('2026-12-24', server);
  await shop.sync();
  shop.watch(WEEK, silent);
  await shop.sync();
  assert.equal(shop.passedBy(shop.known(WEEK)), null);
});

test('the list of the new week stays when the signal is lost right after a tick', async () => {
  const server = serverOf();
  server.nearest = '2026-12-21';
  const storage = storageOf();
  const sunday = phoneOn('2026-12-27', server, storage);
  await sunday.sync();
  sunday.watch(WEEK, silent);
  await sunday.sync();
  sunday.watch(undefined, silent);
  sunday.change({ kind: 'add', text: 'mléko' });
  const { get } = server.api;
  server.api.get = async () => { throw new Unreachable(); };
  await sunday.sync();
  assert.deepEqual([kinds(server), sunday.status().waiting], [['add'], 0]);
  const monday = phoneOn('2026-12-28', server, storage);
  assert.equal(monday.known().monday, WEEK);
  assert.deepEqual(monday.entries(monday.known()).map(({ change }) => change.text), ['mléko']);
  server.api.get = get;
  await monday.sync();
  assert.deepEqual(monday.entries(monday.known(WEEK)), []);
});

test('an answer for a week that is no longer on the screen does not show there', async () => {
  const server = serverOf();
  const shop = phone(server);
  const shown = [];
  const watch = (week) => shop.watch(week, { ...silent, update: ({ page }) => page && shown.push([week, page.monday]) });
  watch('2026-12-21');
  const first = shop.sync();
  await null;
  watch('2027-01-04');
  await first;
  await shop.sync();
  assert.deepEqual(shown, [['2027-01-04', '2027-01-04']]);
});

test('an answer that is not from this app loses nothing', async () => {
  const server = serverOf();
  const storage = storageOf();
  const shop = phone(server, storage);
  await shop.sync();
  shop.change(tick('a'));
  const { api } = server;
  for (const foreign of [{ ok: true }, { monday: WEEK }, [], null]) {
    server.api = { get: async () => foreign, post: async () => foreign };
    const other = phone(server, storage);
    await other.sync();
    assert.deepEqual([other.status().problem, other.status().waiting, other.known().monday], ['offline', 1, WEEK]);
  }
  server.api = api;
  await phone(server, storage).sync();
  assert.deepEqual(kinds(server), ['tick']);
});

test('what a server restored from a backup does not know goes from the screen', async () => {
  const server = serverOf();
  const shop = phone(server);
  await shop.sync();
  shop.change(tick('a'));
  await shop.sync();
  server.made = [];
  await shop.sync();
  assert.deepEqual(shop.entries(shop.known()), []);
});

test('a logout in one tab ends the other one too', async () => {
  const server = serverOf();
  const storage = storageOf();
  const [shop, other] = [phone(server, storage), phone(server, storage)];
  await shop.sync();
  await other.sync();
  // Its answer is on the way.
  const late = other.sync();
  await null;
  const written = [];
  const { setItem } = storage;
  storage.setItem = (key, value) => { written.push(key); setItem(key, value); };
  shop.forget();
  assert.equal(written.length, 1);
  assert.equal(other.heard(written[0]), true);
  other.change(tick('a'));
  await late;
  assert.deepEqual([storage.kept.size, other.known(), other.status().waiting], [0, null, 0]);
  // Somebody logs in there again.
  other.begin();
  other.change(tick('b'));
  await other.sync();
  assert.deepEqual(kinds(server), ['tick']);
});

test('what was refused while no list was open is told with the next one', async () => {
  const server = serverOf();
  const shop = phone(server);
  const { api } = server;
  server.api.post = async (path, body) => ({ ...await api.get('/shopping'), refused: body.changes.map(({ id }) => ({ id, message: 'Nejde to.' })) });
  shop.change({ kind: 'add', text: 'x' });
  await shop.sync();
  const told = [];
  for (let time = 0; time < 2; time += 1) shop.watch(undefined, { ...silent, refused: (messages) => told.push(...messages) });
  assert.deepEqual(told, ['Nejde to.']);
});

test('only for tonight holds today and in this phone', async () => {
  let today = '2026-12-24';
  const storage = storageOf();
  const open = () => shopWith({ storage, api: serverOf().api, newId: () => `id${++given}`, today: () => today });
  const shop = open();
  await shop.sync();
  assert.equal(shop.isOnlyTonight(), false);
  shop.showOnlyTonight(true);
  // A new list does not change it, nor does the end of the app.
  await shop.sync();
  assert.equal(shop.isOnlyTonight(), true);
  assert.equal(open().isOnlyTonight(), true);
  today = '2026-12-25';
  assert.equal(open().isOnlyTonight(), false);
  today = '2026-12-24';
  shop.forget();
  assert.equal(shop.isOnlyTonight(), false);
});

test('what was bought for an older week goes home from the list of this one', async () => {
  const server = serverOf();
  const old = '2026-12-14';
  const bought = (name, more) => ({ key: name, name, need: {}, days: [], meals: [], own: [], marks: ['m'], at_home: false, bought: true, ...more });
  server.items[old] = [
    bought('rýže', { for_dinners: true }), bought('cukr', { for_dinners: true, bought: false, marks: [] }),
    bought('granule', { for_dinners: false, own: [{ ids: ['o1'], text: 'granule' }] }),
  ];
  const sent = [];
  const { api } = server;
  server.api = { ...api, post: (path, body) => {
    sent.push([path, body]);
    return api.post(path, body);
  } };
  const shop = phone(server);
  const pages = [];
  shop.watch(null, { update: ({ page }) => page && pages.push(page.monday), refused: () => {} });
  await shop.sync();
  await shop.tidy(old);
  assert.deepEqual(sent, [[`/shopping/${old}/stock`, { keys: ['rýže'], own: [] }]]);
  // This week stays on the screen, and it is what opens next time.
  assert.deepEqual([...new Set(pages)], [WEEK]);
  assert.equal(server.asked.at(-1).endsWith(old), false, 'this list is asked for again');
  assert.equal(shop.known().monday, WEEK);
  server.problem = new Unreachable();
  await assert.rejects(shop.tidy(old), Unreachable);
});
