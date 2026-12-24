// Three dinners at once and something quick instead of the planned one:
// node --test tests/web/

import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';

import { storageOf } from './storage.mjs';

// Screens it is imported with listen to taps and sizes from the start.
globalThis.document ??= { addEventListener() {}, documentElement: {} };
globalThis.ResizeObserver ??= class { observe() {} };
const { asking, dropAsked, keepAsked, knownAsked } = await import('../../web/js/asked.js');
const { hurry, standsIn } = await import('../../web/js/views/hurry.js');
const { refuseThree, shownAgain, takeBackThree } = await import('../../web/js/views/three.js');

const TODAY = '2027-01-06';
const plain = (text) => text.replaceAll('\u00a0', ' ');
const offers = [{ meal: { id: 4 } }, { meal: { id: 7 } }, { meal: { id: 9 } }];

/** Answers each path with what is given for it and remembers what was sent. */
function server(answers) {
  const sent = [];
  globalThis.fetch = async (path, { method, body }) => {
    sent.push([method, path, JSON.parse(body)]);
    const answer = answers[path];
    return new Response(answer ? JSON.stringify(answer) : null, { status: answer ? 200 : 204, headers: { 'Menu-Version': '1' } });
  };
  return sent;
}

beforeEach(() => { globalThis.localStorage = storageOf(); });

test('the question for the other one is a sentence', () => {
  assert.equal(asking(['Guláš', 'Kari', 'Pizza']), 'Co dnes k večeři: Guláš, Kari, nebo Pizza?');
  assert.equal(asking(['Guláš', 'Kari']), 'Co dnes k večeři: Guláš, nebo Kari?');
  assert.equal(asking(['Guláš']), 'Co dnes k večeři: Guláš?');
});

const answers = { who: 'two', time: '60', home: 'no' };

test('what was offered stays until somebody decides or the day ends', () => {
  assert.equal(knownAsked(TODAY), null);
  keepAsked({ date: TODAY, answers, meals: [4, 7, 9], isSent: false });
  assert.deepEqual(knownAsked(TODAY), { answers, meals: [4, 7, 9], isSent: false });
  keepAsked({ date: TODAY, answers: { ...answers, time: '' }, meals: [4], isSent: true });
  assert.deepEqual(knownAsked(TODAY), { answers: { ...answers, time: '' }, meals: [4], isSent: true });
  assert.equal(knownAsked('2027-01-07'), null);
  // Over a planned dinner they are for that one alone.
  assert.equal(knownAsked(TODAY, 12), null);
  keepAsked({ date: TODAY, over: 12, answers, meals: [4], isSent: true });
  assert.deepEqual(knownAsked(TODAY, 12), { answers, meals: [4], isSent: true });
  assert.equal(knownAsked(TODAY, 13), null);
  assert.equal(knownAsked(TODAY), null);
  dropAsked();
  assert.equal(knownAsked(TODAY), null);
});

test('something broken in the storage is as if nothing was sent', () => {
  localStorage.setItem('menu-asked', '{');
  assert.equal(knownAsked(TODAY), null);
  const good = { version: 1, date: TODAY, over: null, answers, meals: [4, 7], isSent: true };
  const isKnown = (change) => {
    localStorage.setItem('menu-asked', JSON.stringify({ ...good, ...change }));
    return knownAsked(TODAY) !== null;
  };
  assert.equal(isKnown({}), true);
  for (const change of [
    { version: 0 }, { over: 3 }, { answers: null }, { answers: { who: 'two' } }, { answers: { ...answers, who: 'nobody' } },
    { answers: { ...answers, time: 'x' } }, { answers: { ...answers, home: 'x' } }, { meals: null }, { meals: [] },
    { meals: ['4'] }, { meals: [{ id: 4 }] }, { meals: [1, 2, 3, 4] },
  ]) assert.equal(isKnown(change), false, JSON.stringify(change));
});

test('none of the three is said and taken back at once', async () => {
  const sent = server({ '/api/today/three/none': { date: TODAY } });
  const said = await refuseThree(offers);
  assert.deepEqual(await takeBackThree(said), offers);
  assert.deepEqual(sent, [
    ['POST', '/api/today/three/none', { meals: [4, 7, 9] }],
    ['POST', '/api/today/three/back', { meals: [4, 7, 9], date: TODAY }],
  ]);
});

test('the ones from before come as they are now', async () => {
  const sent = server({ '/api/today/three/shown': { offers: offers.slice(1) } });
  assert.deepEqual(await shownAgain([4, 7, 9], 'family'), offers.slice(1));
  assert.deepEqual(sent, [['POST', '/api/today/three/shown', { meals: [4, 7, 9], who: 'family' }]]);
});

test('something quick says where the planned dinner went and goes back as a whole', async () => {
  const day = { date: TODAY, revision: 3, meal: { id: 1, name: 'Guláš' } };
  const sent = server({ '/api/today/hurry': { done: { moved_to: '2027-01-07' } } });
  assert.deepEqual(await hurry(day), { isDone: true, nearest: null });
  await hurry(day, 'nobody');
  const now = { date: TODAY, revision: 5, meal: { id: 2, name: 'Omeleta' } };
  const { says, undo } = standsIn(now, { meal: day.meal, moved_to: '2027-01-07' });
  assert.equal(plain(says), 'Guláš: přesunuto na čtvrtek 7. 1.');
  await undo();
  assert.deepEqual(sent, [
    ['POST', '/api/today/hurry', { date: TODAY, revision: 3, instead: null }],
    ['POST', '/api/today/hurry', { date: TODAY, revision: 3, instead: 'nobody' }],
    ['POST', '/api/today/hurry/back', { date: TODAY, revision: 5 }],
  ]);
  assert.equal(plain(standsIn(now, { meal: day.meal, moved_to: null }).says), 'Guláš: vyřazeno z plánu');
});

test('when nothing is ready there is only what comes nearest', async () => {
  const day = { date: TODAY, revision: 3, meal: { id: 1, name: 'Guláš' } };
  server({ '/api/today/hurry': { done: null, nearest: offers[0] } });
  assert.deepEqual(await hurry(day), { isDone: false, nearest: offers[0] });
});
