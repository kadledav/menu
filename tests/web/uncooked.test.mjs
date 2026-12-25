// "Nakonec jsme nevařili" on the first screen: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { button } from './page.mjs';

const { questionLine } = await import('../../web/js/views/question.js');
const { shop } = await import('../../web/js/shop.js');
const { waysBack } = await import('../../web/js/ways.js');

const TODAY = '2026-12-23';
const GOULASH = { kind: 'taste', date: '2026-12-22', meal_id: 7, name: 'Guláš', free: '2026-12-25', moved: [], tonight: { revision: 4, has_rest: true } };
const DINNER = { date: '2026-12-22', meal_id: 7 };

/**
 * The question, what the server is sent, and what it refuses by its kind and evening.
 * `makesWay` is what goes elsewhere when it comes tonight.
 */
function asked(evening = GOULASH, refuses = () => false, makesWay = [{ meal_id: 8, name: 'Svíčková', again: false, to: '2026-12-25' }]) {
  const sent = [];
  let refused = [];
  // What the server knows of that dinner.
  let now = { ...evening, is_uncooked: false, later: null };
  // And what is planned for tonight once it is taken back.
  let tonight = { id: 8, name: 'Svíčková' };
  globalThis.fetch = async (path, { method, body }) => {
    if (path === '/api/week/2026-12-21') return Response.json([{ date: TODAY, meal: tonight }], { headers: { 'Menu-Version': 'test' } });
    if (method === 'GET') {
      assert.equal(path, `/api/evening/${evening.date}`);
      return Response.json(now, { headers: { 'Menu-Version': 'test' } });
    }
    const { changes } = JSON.parse(body);
    for (const { id, ...change } of changes ?? []) {
      sent.push(change);
      const moved = change.over ? makesWay : [];
      if (!refuses(change)) now = { ...now, is_uncooked: change.kind === 'uncooked', later: change.to ?? null, moved };
      if (refuses(change)) refused.push({ id, message: 'Ten den už je mezitím naplánovaný jinak.' });
    }
    const page = {
      monday: '2026-12-21', today: TODAY, stamp: 1, items: [], offered: [], departments: [], not_put_away: [], without_ingredients: [],
    };
    const answer = Response.json({ refused, ...page }, { headers: { 'Menu-Version': 'test' } });
    refused = [];
    return answer;
  };
  const { element: line, ...question } = questionLine(evening, async () => {}, waysBack(document.body), TODAY, () => sent.push('rest'));
  const otherPhone = (change) => { now = { ...now, ...change }; };
  const stays = () => { tonight = { id: 7, name: 'Guláš' }; };
  return { sent, line, question, otherPhone, stays, says: () => line.textContent.replaceAll('\u00a0', ' ') };
}

test('a dinner that was not cooked goes to Friday, and back', async () => {
  const { sent, line, says } = asked();
  await button(line, 'Nakonec jsme nevařili').tap();
  assert.match(says(), /Guláš: nevařilo se, suroviny zůstávají doma\./);
  await button(line, 'Dát na pátek').tap();
  assert.match(says(), /Guláš: naplánováno na pátek 25\. 12\.(?!\.)/);
  assert.equal(button(line, 'Nechat být'), undefined);
  await button(line, 'Vrátit').tap();
  assert.match(says(), /Včera: Guláš\. Jaké to bylo\?/);
  assert.deepEqual(sent, [
    { kind: 'uncooked', ...DINNER },
    { kind: 'uncooked', ...DINNER, to: '2026-12-25' },
    { kind: 'cooked', ...DINNER },
  ]);
});

test('it comes tonight over what is planned, and says where that went', async () => {
  const { sent, line, says } = asked();
  await button(line, 'Nakonec jsme nevařili').tap();
  assert.ok(button(line, 'Dát na pátek'));
  await button(line, 'Dáme si to dnes').tap();
  assert.match(says(), /Guláš: naplánováno na dnešek\. Svíčková: přesunuto na pátek 25\. 12\.Vrátit$/);
  await button(line, 'Vrátit').tap();
  assert.deepEqual(sent, [
    { kind: 'uncooked', ...DINNER },
    { kind: 'uncooked', ...DINNER, to: TODAY, over: 4 },
    { kind: 'cooked', ...DINNER },
  ]);
});

test('it says who the dinner that made way is for, and where its second evening went', async () => {
  const six = { who: 'family', portions: 6 };
  const goes = (again, to, people) => ({ meal_id: 8, name: 'Svíčková', again, to, people });
  const { line, says } = asked(GOULASH, undefined, [goes(false, '2026-12-25', six), goes(true, '2026-12-26', six)]);
  await button(line, 'Nakonec jsme nevařili').tap();
  await button(line, 'Dáme si to dnes').tap();
  assert.match(says(), /Svíčková: přesunuto na pátek 25\. 12\. pro rodinu, 6 porcí, druhý večer na sobotu 26\. 12\. taky\.Vrátit$/);
});

test('an evening changed since stays when it is taken back, and that is said', async () => {
  const before = globalThis.document.getElementById;
  const notices = [];
  const box = { classList: { add() {}, remove() {} }, set textContent(text) { notices.push(text.replaceAll('\u00a0', ' ')); } };
  globalThis.document.getElementById = () => box;
  globalThis.document.querySelector ??= () => null;
  for (const isChanged of [false, true]) {
    const { line, stays, says } = asked();
    await button(line, 'Nakonec jsme nevařili').tap();
    await button(line, 'Dáme si to dnes').tap();
    if (isChanged) stays();
    await button(line, 'Vrátit').tap();
    assert.match(says(), /Včera: Guláš\. Jaké to bylo\?/);
    assert.equal(notices.length, isChanged ? 1 : 0);
  }
  assert.match(notices[0], /^Na středu 23\. 12\. zůstává, co je v plánu: mezitím to někdo změnil\.$/);
  globalThis.document.getElementById = before;
});

test('the words follow the other phone, and no evening is named that is not true', async () => {
  const { line, says, question, otherPhone } = asked();
  await button(line, 'Nakonec jsme nevařili').tap();
  // The day it was to be over has another dinner now, and Friday is taken.
  otherPhone({ free: null, tonight: { revision: 9, has_rest: false } });
  assert.ok(await question.isTrue());
  assert.equal(button(line, 'Dát na pátek'), undefined);
  assert.ok(question.isDeciding());
  await button(line, 'Dáme si to dnes').tap();
  const back = button(line, 'Vrátit');
  otherPhone({ moved: [] });
  assert.ok(await question.isTrue());
  assert.match(says(), /Guláš: naplánováno na dnešek\.Vrátit$/);
  assert.equal(button(line, 'Vrátit'), back);
  otherPhone({ later: null });
  assert.equal(await question.isTrue(), false);
});

test('what was left is asked about only where it can be eaten', async () => {
  const { sent, line } = asked();
  await button(line, 'Zbylo, dáme si to dnes').tap();
  assert.deepEqual(sent, ['rest']);
  for (const tonight of [null, { revision: 4, has_rest: false }]) {
    assert.equal(button(asked({ ...GOULASH, tonight }).line, 'Zbylo, dáme si to dnes'), undefined);
  }
});

test('it can be left at that', async () => {
  const { sent, line, says } = asked({ ...GOULASH, free: TODAY });
  await button(line, 'Nakonec jsme nevařili').tap();
  assert.ok(button(line, 'Dáme si to dnes'));
  await button(line, 'Nechat být').tap();
  assert.match(says(), /Guláš: nepočítá se jako snědené\./);
  assert.ok(button(line, 'Vrátit'));
  assert.deepEqual(sent, [{ kind: 'uncooked', ...DINNER }]);
});

test('without a free evening none is offered', async () => {
  const { line, says } = asked({ ...GOULASH, free: null, tonight: null });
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
  assert.ok(button(second.line, 'Dáme si to dnes'));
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

test('without a connection it does not say that it is planned', async () => {
  const { line, says, question } = asked();
  const online = globalThis.fetch;
  globalThis.document.getElementById = () => ({ classList: { add() {}, remove() {} } });
  globalThis.document.querySelector = () => null;
  globalThis.document.body = { append() {} };
  globalThis.fetch = async () => { throw new TypeError('offline'); };
  await button(line, 'Nakonec jsme nevařili').tap();
  await button(line, 'Dáme si to dnes').tap();
  assert.match(says(), /Guláš: naplánuje se na dnešek, až bude spojení\./);
  assert.ok(button(line, 'Vrátit'));
  assert.ok(question.isWaiting());
  assert.ok(await question.isTrue());
  assert.match(says(), /až bude spojení/);

  // It is sent from any screen.
  globalThis.fetch = online;
  await shop.sync();
  assert.ok(await question.isTrue());
  assert.match(says(), /Guláš: naplánováno na dnešek\. Svíčková: přesunuto na pátek 25\. 12\.Vrátit$/);
  assert.equal(question.isWaiting(), false);
});
