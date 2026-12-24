// Another dinner of this week tonight, and back: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';

// Screens it is imported with listen to taps and sizes from the start.
globalThis.document ??= { addEventListener() {}, documentElement: {} };
globalThis.ResizeObserver ??= class { observe() {} };
const { swapTonight } = await import('../../web/js/views/move.js');

const TODAY = '2027-01-06';
const THURSDAY = '2027-01-07';
const PIZZA = { id: 1, name: 'Pizza' };
const STEAK = { id: 2, name: 'Řízky' };
const plain = (text) => text.replaceAll('\u00a0', ' ');

/** A server with the two days, which only checks revisions and moves dinners. */
function household(tonight, thursday) {
  const days = new Map([[TODAY, tonight], [THURSDAY, thursday]].map(([date, day]) => [date, { date, portions: null, revision: 1, ...day }]));
  globalThis.fetch = async (path, { method, body }) => {
    const answer = (status, json = null) => new Response(json && JSON.stringify(json), { status, headers: { 'Menu-Version': '1' } });
    const sent = body && JSON.parse(body);
    if (path.startsWith('/api/week/')) return answer(200, [...days.values()]);
    if (path === '/api/move') {
      const [from, to] = [days.get(sent.from.date), days.get(sent.to.date)];
      if (from.revision !== sent.from.revision || to.revision !== sent.to.revision) return answer(409, { message: 'Mezitím' });
      // A day without a dinner takes the people over with it.
      const eaters = to.meal ? { who: to.who, portions: to.portions } : { who: from.who, portions: from.portions };
      days.set(from.date, { ...from, meal: to.meal, revision: from.revision + 1 });
      days.set(to.date, { ...to, ...eaters, meal: from.meal, revision: to.revision + 1 });
      return answer(204);
    }
    assert.equal(method, 'PUT');
    const day = days.get(path.split('/').at(-1));
    assert.equal(sent.revision, day.revision);
    days.set(day.date, { ...day, who: sent.who, portions: sent.portions, revision: day.revision + 1 });
    return answer(204);
  };
  const shown = (date) => { const { meal, who, portions } = days.get(date); return [meal?.name ?? null, who, portions]; };
  return { days, both: () => [shown(TODAY), shown(THURSDAY)] };
}

test('two dinners change places and go back', async () => {
  const { days, both } = household({ meal: PIZZA, who: 'two' }, { meal: STEAK, who: 'family' });
  const { says, undo } = await swapTonight(days.get(TODAY), days.get(THURSDAY));
  assert.equal(plain(says), 'Pizza: přesunuto na čtvrtek 7. 1.');
  assert.deepEqual(both(), [['Řízky', 'two', null], ['Pizza', 'family', null]]);
  await undo();
  assert.deepEqual(both(), [['Pizza', 'two', null], ['Řízky', 'family', null]]);
});

test('an empty evening says which day is empty now, and gets its people back', async () => {
  const { days, both } = household({ meal: null, who: 'two' }, { meal: STEAK, who: 'family', portions: 6 });
  const { says, undo } = await swapTonight(days.get(TODAY), days.get(THURSDAY));
  assert.equal(plain(says), 'Na čtvrtek 7. 1. teď není nic naplánované.');
  assert.deepEqual(both(), [['Řízky', 'family', 6], [null, 'family', 6]]);
  await undo();
  assert.deepEqual(both(), [[null, 'two', null], ['Řízky', 'family', 6]]);
});

test('nothing goes back over a change of the other phone', async () => {
  const { days, both } = household({ meal: PIZZA, who: 'two' }, { meal: STEAK, who: 'family' });
  const { undo } = await swapTonight(days.get(TODAY), days.get(THURSDAY));
  days.set(THURSDAY, { ...days.get(THURSDAY), meal: { id: 3, name: 'Guláš' }, revision: 9 });
  await assert.rejects(undo, /změnil někdo jiný/);
  assert.equal(both()[1][0], 'Guláš');
});
