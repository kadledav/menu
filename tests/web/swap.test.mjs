// Another dinner of this week tonight, and back: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';

// Screens it is imported with listen to taps and sizes from the start.
globalThis.document ??= { addEventListener() {}, documentElement: {} };
globalThis.ResizeObserver ??= class { observe() {} };
const { changed, cookOnce, swapTonight, whereTo } = await import('../../web/js/views/move.js');

const TODAY = '2027-01-06';
const THURSDAY = '2027-01-07';
const PIZZA = { id: 1, name: 'Pizza' };
const STEAK = { id: 2, name: 'Řízky' };
const plain = (text) => text.replaceAll('\u00a0', ' ');

/** A server with the two days, which only checks revisions and moves dinners. */
function household(tonight, thursday, moved = []) {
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
      return answer(200, { undo: [from, to].map((day) => ({ ...day, revision: day.revision + 1 })), moved });
    }
    assert.deepEqual([method, path], ['POST', '/api/undo']);
    if (sent.days.some((day) => days.get(day.date).revision !== day.revision)) return answer(409, { message: 'Mezitím to změnil někdo jiný' });
    for (const day of sent.days) days.set(day.date, { ...day, revision: day.revision + 1 });
    return answer(200, { undo: [], moved: [] });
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

test('food that is cooked already says where it went by itself', async () => {
  const tonight = { meal: PIZZA, who: 'two', cooked_on: '2027-01-05', good_until: '2027-01-08' };
  const says = async (to) => {
    const { days } = household(tonight, { meal: STEAK, who: 'family' }, [{ meal_id: 1, name: 'Pizza', again: true, to }]);
    return plain((await swapTonight(days.get(TODAY), days.get(THURSDAY))).says);
  };
  assert.equal(await says('2027-01-08'), 'Pizza: přesunuto na pátek 8. 1.');
  assert.equal(await says(null), 'Pizza: vyřazeno z plánu');
});

test('the other evening of a dish is told of when it goes elsewhere', () => {
  const answer = (to) => ({ undo: [], moved: [{ meal_id: 1, name: 'Pizza', again: true, to }] });
  assert.equal(changed('pátek: změněno', { undo: [], moved: [] }).says, 'Pátek: změněno');
  assert.equal(plain(changed('Pizza: na pátek', answer(THURSDAY)).says), 'Pizza: na pátek, druhý večer na čtvrtek 7. 1.');
  assert.equal(plain(changed('Pizza: na pátek', answer(null)).says), 'Pizza: na pátek, druhý večer už v plánu není');
  // For whom, when that is not what one would think; the same people only once.
  const six = { who: 'family', portions: 6 };
  const forSix = { undo: [], moved: [{ meal_id: 1, name: 'Pizza', again: true, to: THURSDAY, people: six }] };
  assert.equal(plain(changed('Pizza: na pátek', forSix).says), 'Pizza: na pátek, druhý večer na čtvrtek 7. 1. pro rodinu, 6 porcí');
  const first = whereTo(PIZZA, TODAY, six);
  assert.equal(plain(changed(first, forSix).says), 'Pizza: přesunuto na středu 6. 1. pro rodinu, 6 porcí, druhý večer na čtvrtek 7. 1. taky');
  // Of another dish than the one that was planned.
  assert.equal(plain(changed('Řízky: na pátek', answer(THURSDAY)).says), 'Řízky: na pátek. Pizza: druhý večer na čtvrtek 7. 1.');
});

test('a dish is cooked once only as the page shows it', async () => {
  const day = { date: TODAY, revision: 4, meal: PIZZA, again: THURSDAY };
  const sent = [];
  let status = 200;
  globalThis.fetch = async (path, { body }) => {
    sent.push([path, JSON.parse(body)]);
    const said = status === 200 ? { undo: [], moved: [{ meal_id: 1, name: 'Pizza', again: true, to: null }] } : { message: 'Mezitím' };
    return Response.json(said, { status, headers: { 'Menu-Version': '1' } });
  };
  assert.equal(plain((await cookOnce(day)).says), 'Na čtvrtek 7. 1. zatím nic');
  // The server knows whether that evening is still of this dish.
  assert.deepEqual(sent, [['/api/once', { cooked: { date: TODAY, revision: 4 }, again: THURSDAY }]]);
  status = 409;
  await assert.rejects(cookOnce(day), /Mezitím/);
});
