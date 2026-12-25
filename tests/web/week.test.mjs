// The week: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';

import './page.mjs';
import { storageOf } from './storage.mjs';

globalThis.localStorage = storageOf();
const { week } = await import('../../web/js/views/week.js');
const { leaveUndo } = await import('../../web/js/views/undo.js');

const START = { today: '2027-01-06', monday: '2027-01-04', week: '2027-01-04', meal_count: 9 };
const day = (number, more = {}) => ({ date: `2027-01-${String(number).padStart(2, '0')}`, who: 'two', meal: null, revision: 1, ...more });
const plain = (text) => text.replaceAll('\u00a0', ' ');

/** The week with these days. */
async function shown(days, monday) {
  globalThis.fetch = async () => Response.json(days, { headers: { 'Menu-Version': '1' } });
  return week(START, monday);
}
const byClass = (screen, name) => screen.all.find((element) => element.getAttribute('class')?.split(' ').includes(name));

test('the way back is above the buttons and not over them', async () => {
  leaveUndo({ says: 'Týden je uložený.', undo: async () => {} });
  const screen = await shown([day(6), day(7)]);
  const [bar, actions] = byClass(screen, 'dock').children;
  assert.equal(bar.hidden, false);
  assert.match(bar.textContent, /Týden je uložený/);
  assert.match(actions.textContent, /Naplánovat týden/);
});

test('a week that is over has no buttons, but a way back', async () => {
  leaveUndo({ says: 'Hotovo.', undo: async () => {} });
  const screen = await shown([day(1)], '2026-12-28');
  assert.equal(byClass(screen, 'dock'), undefined);
  assert.equal(byClass(screen, 'undo').hidden, false);
});

test('a dinner that nobody had is named', async () => {
  const screen = await shown([
    day(4, { is_uncooked: true, uncooked_name: 'Guláš' }), day(5, { is_uncooked: true, uncooked_name: 'Kari', cooked_on: '2027-01-03' }),
  ]);
  assert.match(plain(screen.textContent), /Guláš: nevařilo se.*Kari: nejedlo se/);
});

test('an evening without meat is known by it, and a dinner with meat is told of', async () => {
  const goulash = { id: 1, name: 'Guláš', minutes: 60 };
  const lines = async (more) => plain((await shown([day(7, { is_meatless: true, ...more })])).textContent);
  assert.match(await lines({}), /Zatím nic.*bez masa/);
  assert.match(await lines({ meal: goulash }), /Guláš.*bez masa/);
  assert.match(await lines({ meal: goulash, clash: 'yes' }), /Má být bez masa, ale tohle jídlo maso má\.Vybrat jiné/);
  assert.doesNotMatch(await lines({ is_meatless: false, meal: goulash }), /masa/);
  // Of the past nothing can be changed.
  assert.doesNotMatch(plain((await shown([day(4, { is_meatless: true, meal: goulash, clash: 'yes' })])).textContent), /Vybrat jiné/);
});
