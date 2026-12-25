// The shopping list as it is drawn: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import './page.mjs';
import { storageOf } from './storage.mjs';

globalThis.localStorage = storageOf();

const WEEK = '2026-12-28';
const GARLIC = {
  key: 'cesnk', name: 'česnek', quantity: '15 stroužků', dinner_quantity: null, department: 'produce', need: { stroužek: 15 },
  days: [WEEK], meals: ['Česnečka'], for_dinners: true, own: [], already: null, marks: [], at_home: false, bought: false,
  had: false, tonight: null, maybe_home: false,
};
const DEPARTMENTS = [{ code: 'produce', title: 'Zelenina a ovoce' }];
const PAGE = {
  monday: WEEK, current: WEEK, today: WEEK, opened: null, stamp: 1, items: [GARLIC], offered: [], departments: DEPARTMENTS,
  not_put_away: [], without_ingredients: [], staples: [],
};
globalThis.fetch = async () => Response.json(PAGE, { headers: { 'Menu-Version': '1' } });

const { shopping } = await import('../../web/js/views/shopping.js');
const { openLine } = await import('../../web/js/views/line.js');
const plain = (text) => text.replaceAll('\u00a0', ' ');
const HEADS = '15 stroužků (2 palice)';

test('heads of garlic are in the list and on the sheet of the line', async () => {
  const list = await shopping({}, WEEK);
  const quantities = list.all.filter((element) => element.getAttribute('class') === 'quantity');
  assert.deepEqual(quantities.map(({ textContent }) => plain(textContent)), [HEADS]);

  openLine(GARLIC, DEPARTMENTS, { change: () => {}, have: () => {} });
  const [sheet] = document.body.children;
  const notes = sheet.all.filter(({ tag }) => tag === 'p').map(({ textContent }) => plain(textContent));
  assert.ok(notes.includes(`Koupit ${HEADS}`), notes.join('\n'));
});

test('fish for a later dinner has a quiet note, until it is bought and only when the server says so', async () => {
  const notes = async (line) => {
    PAGE.items = [{ ...GARLIC, key: 'losos', name: 'losos', ...line }];
    PAGE.stamp += 1;
    const list = await shopping({}, WEEK);
    const small = list.all.filter((element) => element.getAttribute('class') === 'later');
    return small.map(({ textContent }) => plain(textContent));
  };
  assert.deepEqual(await notes({ too_early_for: ['2027-01-01'] }), ['na pátek, kupte později nebo zamražte']);
  assert.deepEqual(await notes({ too_early_for: ['2027-01-01'], bought: true, marks: ['a'] }), []);
  assert.deepEqual(await notes({ too_early_for: [] }), []);
  const own = [{ ids: ['b'], text: 'losos 200 g', amounts: null }];
  assert.deepEqual(await notes({ too_early_for: ['2027-01-01'], own }), []);
  // Kept in the phone since version 0.8.
  assert.deepEqual(await notes({}), []);
});
