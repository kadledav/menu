// Three dinners at once and something quick instead of the planned one:
// node --test tests/web/

import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';

import { storageOf } from './storage.mjs';

// Screens it is imported with listen to taps and sizes from the start.
globalThis.document ??= { addEventListener() {}, documentElement: {} };
globalThis.ResizeObserver ??= class { observe() {} };
const { asking, keepSent, untoldSent } = await import('../../web/js/asked.js');
const { hurry, standsIn } = await import('../../web/js/views/hurry.js');
const { openThree, refuseThree, sharedThree, takeBackThree, tellSent, tellSentAgain } = await import('../../web/js/views/three.js');

const TODAY = '2027-01-06';
const plain = (text) => text.replaceAll('\u00a0', ' ');
const offers = [{ meal: { id: 4 } }, { meal: { id: 7 } }, { meal: { id: 9 } }];

/** Answers each path with what is given for it and remembers what was sent. */
function server(answers) {
  const sent = [];
  globalThis.fetch = async (path, { method, body }) => {
    sent.push(body ? [method, path, JSON.parse(body)] : [method, path]);
    const answer = answers[path];
    if (answer instanceof Error) throw answer;
    if (typeof answer === 'number') return Response.json({ message: 'Ne.' }, { status: answer, headers: { 'Menu-Version': '1' } });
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

const SENT = '/api/today/three/sent';

test('the server hears that they were sent, at the latest the next time', async () => {
  let sent = server({});
  await tellSent(TODAY, 5);
  assert.deepEqual(sent, [['POST', SENT, { number: 5 }]]);
  assert.equal(untoldSent(TODAY), null);

  // Without a connection.
  server({ [SENT]: new Error('offline') });
  await tellSent(TODAY, 6);
  assert.equal(untoldSent(TODAY), 6);
  await tellSentAgain(TODAY);
  assert.equal(untoldSent(TODAY), 6);
  sent = server({});
  await tellSentAgain(TODAY);
  await tellSentAgain(TODAY);
  assert.deepEqual(sent, [['POST', SENT, { number: 6 }]]);

  // Other ones came meanwhile: whoever has just sent them hears of it, later nobody does.
  server({ [SENT]: 409 });
  await assert.rejects(tellSent(TODAY, 7), /Ne\./);
  keepSent(TODAY, 7);
  await tellSentAgain(TODAY);
  assert.equal(untoldSent(TODAY), null);
});

test('what was sent another day or is broken is as if nothing was sent', () => {
  keepSent(TODAY, 3);
  assert.equal(untoldSent('2027-01-07'), null);
  for (const kept of ['{', 'null', JSON.stringify({ version: 1, date: TODAY, meals: [4, 7], isSent: true }),
    JSON.stringify({ version: 2, date: TODAY, number: '3' })]) {
    localStorage.setItem('menu-asked', kept);
    assert.equal(untoldSent(TODAY), null, kept);
  }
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

const three = { number: 5, who: 'two', max_minutes: 60, prefer_at_home: false, use_up: false, new_dishes: false, is_sent: true, offers };

test('both phones offer the same with what it went by', async () => {
  const known = { number: 5, isSent: true, offers, answers: { who: 'two', time: '60', home: 'no' } };
  server({ '/api/today/three': three });
  assert.deepEqual(await sharedThree(), known);
  const wish = { who: 'family' };
  const sent = server({ '/api/today/three': { three, is_others: true } });
  assert.deepEqual(await openThree(wish, 4), { three: known, isOthers: true });
  await openThree(wish, null, { meals: [4], isSent: true });
  assert.deepEqual(sent, [
    ['PUT', '/api/today/three', { who: 'family', instead_of: 4, meals: null, is_sent: false }],
    ['PUT', '/api/today/three', { who: 'family', instead_of: null, meals: [4], is_sent: true }],
  ]);
  for (const [change, home] of [[{ use_up: true }, 'use_up'], [{ new_dishes: true }, 'new'], [{ prefer_at_home: true }, 'yes']]) {
    server({ '/api/today/three': { ...three, max_minutes: null, ...change } });
    assert.deepEqual((await sharedThree()).answers, { who: 'two', time: '', home });
  }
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
  const two = { who: 'two', portions: null };
  assert.equal(plain(standsIn(now, { meal: day.meal, moved_to: '2027-01-07', people: two }).says), 'Guláš: přesunuto na čtvrtek 7. 1. pro dva');
  assert.equal(plain(standsIn(now, { meal: day.meal, moved_to: null }).says), 'Guláš: vyřazeno z plánu');
});

test('when nothing is ready there is only what comes nearest', async () => {
  const day = { date: TODAY, revision: 3, meal: { id: 1, name: 'Guláš' } };
  server({ '/api/today/hurry': { done: null, nearest: offers[0] } });
  assert.deepEqual(await hurry(day), { isDone: false, nearest: offers[0] });
});
