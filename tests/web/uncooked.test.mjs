// "Nakonec jsme nevařili" on the first screen: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { button } from './page.mjs';

const { questionLine } = await import('../../web/js/views/question.js');
const { waysBack } = await import('../../web/js/ways.js');

const TODAY = '2026-12-23';
const GOULASH = { kind: 'taste', date: '2026-12-22', meal_id: 7, name: 'Guláš', free: '2026-12-25' };
const DINNER = { date: '2026-12-22', meal_id: 7 };

/** The question, what the server is sent, and what it refuses by its kind and evening. */
function asked(evening = GOULASH, refuses = () => false) {
  const sent = [];
  let refused = [];
  globalThis.fetch = async (path, { body }) => {
    const { changes } = JSON.parse(body);
    for (const { id, ...change } of changes ?? []) {
      sent.push(change);
      if (refuses(change)) refused.push({ id, message: 'Ten den už je mezitím naplánovaný jinak.' });
    }
    const page = {
      monday: '2026-12-21', today: TODAY, stamp: 1, items: [], offered: [], departments: [], not_put_away: [], without_ingredients: [],
    };
    const answer = Response.json({ refused, ...page }, { headers: { 'Menu-Version': 'test' } });
    refused = [];
    return answer;
  };
  const { element: line } = questionLine(evening, async () => {}, waysBack(document.body), TODAY);
  return { sent, line, says: () => line.textContent.replaceAll('\u00a0', ' ') };
}

test('a dinner that was not cooked goes to Friday, and back', async () => {
  const { sent, line, says } = asked();
  await button(line, 'Nakonec jsme nevařili').tap();
  assert.match(says(), /Guláš: nevařilo se, suroviny zůstávají doma\./);
  await button(line, 'Dát na pátek').tap();
  assert.match(says(), /Guláš: naplánováno na pátek 25\. 12\./);
  assert.equal(button(line, 'Nechat být'), undefined);
  await button(line, 'Vrátit').tap();
  assert.match(says(), /Včera: Guláš\. Jaké to bylo\?/);
  assert.deepEqual(sent, [
    { kind: 'uncooked', ...DINNER },
    { kind: 'uncooked', ...DINNER, to: '2026-12-25' },
    { kind: 'cooked', ...DINNER },
  ]);
});

test('it can be left at that', async () => {
  const { sent, line, says } = asked({ ...GOULASH, free: TODAY });
  await button(line, 'Nakonec jsme nevařili').tap();
  assert.ok(button(line, 'Dát na dnešek'));
  await button(line, 'Nechat být').tap();
  assert.match(says(), /Guláš: nepočítá se jako snědené\./);
  assert.ok(button(line, 'Vrátit'));
  assert.deepEqual(sent, [{ kind: 'uncooked', ...DINNER }]);
});

test('without a free evening none is offered', async () => {
  const { line, says } = asked({ ...GOULASH, free: null });
  await button(line, 'Nakonec jsme nevařili').tap();
  assert.match(says(), /nepočítá se jako snědené/);
  assert.deepEqual(line.all.filter(({ tag }) => tag === 'button').map(({ textContent }) => textContent), ['Vrátit']);
});

test('of a dish for two evenings both fall, but what is cooked is there still', async () => {
  const first = asked({ ...GOULASH, free: TODAY, again: TODAY });
  await button(first.line, 'Nakonec jsme nevařili').tap();
  assert.match(first.says(), /suroviny zůstávají doma\. Druhý večer z plánu zmizel\./);
  const second = asked({ ...GOULASH, free: TODAY, is_cooked: true });
  await button(second.line, 'Nakonec jsme to nejedli').tap();
  assert.match(second.says(), /Guláš: zůstalo uvařené\./);
  assert.ok(button(second.line, 'Dát na dnešek'));
});

test('an answer about the taste names the dish', async () => {
  const { line, says } = asked();
  await button(line, 'Už ne').tap();
  assert.match(says(), /^Guláš: už se nebude nabízet\./);
});

test('what was had on the other evening is not taken back', async () => {
  const { line, says } = asked(GOULASH, ({ kind }) => kind === 'cooked');
  globalThis.document.getElementById = () => ({ classList: { add() {}, remove() {} } });
  globalThis.document.querySelector = () => null;
  globalThis.document.body = { append() {} };
  await button(line, 'Nakonec jsme nevařili').tap();
  await button(line, 'Dát na pátek').tap();
  await button(line, 'Vrátit').tap();
  assert.match(says(), /Guláš: naplánováno na pátek/);
});

// The last one: what it does not get through waits for the next.
test('without a connection it does not say that it is planned', async () => {
  const { line, says } = asked();
  globalThis.document.getElementById = () => ({ classList: { add() {}, remove() {} } });
  globalThis.document.querySelector = () => null;
  globalThis.document.body = { append() {} };
  globalThis.fetch = async () => { throw new TypeError('offline'); };
  await button(line, 'Nakonec jsme nevařili').tap();
  await button(line, 'Dát na pátek').tap();
  assert.match(says(), /Guláš: naplánuje se na pátek 25\. 12\., až bude spojení\./);
  assert.ok(button(line, 'Vrátit'));
});
