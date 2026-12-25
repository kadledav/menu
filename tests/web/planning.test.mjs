// "Naplánovat rovnou": node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { button } from './page.mjs';
import { storageOf } from './storage.mjs';

globalThis.localStorage = storageOf();
globalThis.location = { hash: '' };
globalThis.scrollTo = () => {};
const { planning } = await import('../../web/js/views/planning.js');
const { takeLeftUndo } = await import('../../web/js/views/undo.js');

const START = { today: '2027-01-04', monday: '2027-01-04', meal_count: 2 };
const day = (number, more) => ({ date: `2027-01-0${number}`, who: 'two', eaters: 'two', meal: null, revision: 0, chosen: true, past: false, ...more });
const [KARI, STEW] = [{ id: 1, name: 'Kari' }, { id: 2, name: 'Guláš' }];

/** What is said once these days are planned at once. */
async function said(days) {
  const setup = { monday: START.monday, weeks: [{ monday: START.monday, days: days.map(({ date, chosen }) => day(Number(date.at(-1)), { chosen })) }], has_tips: false, workday_minutes: null };
  globalThis.fetch = async (path, { method } = {}) => {
    const answer = path === '/api/planning/start' ? null : method === 'POST' ? { days, undo: [], moved: [] } : setup;
    return Response.json(answer, { headers: { 'Menu-Version': '1' } });
  };
  await button(await planning(START), 'Naplánovat rovnou').tap();
  return takeLeftUndo().says.replaceAll('\u00a0', ' ');
}

test('a dish that comes more than once is said', async () => {
  assert.equal(
    await said([day(4, { meal: KARI }), day(5, { meal: STEW }), day(6, { meal: KARI }), day(7, { meal: STEW }), day(8, { meal: KARI })]),
    'Týden je naplánovaný. Třikrát v něm teď je: Kari (pondělí, středa a pátek). Dvakrát v něm teď je: Guláš (úterý a čtvrtek).',
  );
});

test('but not one that is cooked for two evenings, or that was there before', async () => {
  const planned = [day(6, { meal: STEW, chosen: false }), day(7, { meal: STEW, chosen: false })];
  assert.equal(await said([day(4, { meal: KARI }), day(5, { meal: KARI, cooked_on: '2027-01-04' }), ...planned]), 'Týden je naplánovaný.');
});
