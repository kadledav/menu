// What the screen Dnes remembers: node --test tests/web/

import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';

import { button, scrolledTo } from './page.mjs';
import { storageOf } from './storage.mjs';

globalThis.localStorage = storageOf();
globalThis.scrollTo = () => {};
Object.assign(document, { querySelector: () => null, querySelectorAll: () => [] });
Object.defineProperty(globalThis, 'navigator', { value: { share: async () => {} }, configurable: true });
const { tonight, tonightAgain } = await import('../../web/js/views/tonight.js');

const TODAY = '2027-01-06';
const START = { today: TODAY, monday: '2027-01-04', meal_count: 9, tip_count: 0 };
const meal = (id, name) => ({ id, name, minutes: 20, photo: null, revision: 1, tip: false });
const GOULASH = meal(1, 'Guláš');
const plain = (text) => text.replaceAll('\u00a0', ' ');

/** The server with this plan for today. Each three it offers are other ones. */
let server;

globalThis.fetch = async (path, { method, body } = {}) => {
  const asked = body && JSON.parse(body);
  const { day } = server;
  const offered = (ids) => ({ offers: ids.map((id) => ({ meal: meal(id, `Jídlo ${id}!`), ingredients: 1, missing: [], takes: [] })) });
  const answer = () => {
    if (path === '/api/today') return { day, eaters: 'family', question: server.question, max_minutes: null, waiting: server.waiting };
    if (path === '/api/evening/2027-01-05') return server.evening;
    if (path === '/api/shopping/changes') {
      return {
        monday: START.monday, today: TODAY, stamp: 1,
        refused: asked.changes.filter(server.refuses).map(({ id }) => ({ id, message: 'Mezitím je to jinak.' })), items: [], offered: [], departments: [], not_put_away: [], without_ingredients: [],
      };
    }
    if (path === '/api/week/2027-01-04') return server.week;
    if (path === '/api/move') {
      const [thursday] = server.week;
      server.day = { ...day, meal: thursday.meal, revision: day.revision + 1 };
      server.week = [server.day, { ...thursday, meal: day.meal, revision: thursday.revision + 1 }];
      return { undo: server.week.map(({ date, revision }) => ({ date, revision })), moved: [] };
    }
    if (path === '/api/today/swaps') return server.swaps ?? [];
    if (path === '/api/pantry') return [];
    if (path.startsWith('/api/meals/')) return { ...day.meal, portions: 3, missing: [], scaled: [], steps: '' };
    if (path === '/api/today/hurry') {
      server.day = { ...day, meal: meal(2, 'Omeleta'), revision: day.revision + 2 };
      server.waiting = { meal: day.meal, moved_to: '2027-01-07' };
      return { done: { moved_to: '2027-01-07' } };
    }
    if (path === '/api/today/hurry/back') {
      assert.equal(asked.revision, day.revision);
      server.day = { ...day, meal: server.waiting.meal, revision: day.revision + 2 };
      server.waiting = null;
      return null;
    }
    if (path === '/api/today/three/shown') return offered(asked.meals);
    if (path === '/api/today/three') {
      const first = 10 + 3 * server.dealt;
      server.dealt += 1;
      return offered([first, first + 1, first + 2]);
    }
    throw new Error(`${method} ${path}`);
  };
  return Response.json(answer(), { headers: { 'Menu-Version': '1' } });
};

/** As the page does it: what is drawn is shown only then. */
const open = async () => {
  const screen = await tonight(START);
  document.body.replaceChildren(screen);
  return screen;
};
const tap = (screen, text) => {
  const found = screen.all.find((element) => element.tag === 'button' && plain(element.textContent) === text);
  assert.ok(found, `${text} in ${plain(screen.textContent)}`);
  return found.tap();
};
const shown = (screen) => [...plain(screen.textContent).matchAll(/Jídlo (\d+)!/g)].map(([, id]) => Number(id));

beforeEach(() => {
  localStorage.kept.clear();
  server = { day: { date: TODAY, who: 'family', meal: GOULASH, revision: 1, portions: null }, waiting: null, dealt: 0, question: null, evening: null, refuses: () => false };
  scrolledTo.length = 0;
});

test('three over the planned dinner are the same after a reload', async () => {
  let screen = await open();
  await tap(screen, 'Něco jiného');
  await tap(screen, 'Nabídnout jiná jídla');
  assert.deepEqual(shown(screen), [10, 11, 12]);
  // The planned dinner first, and then the same ones.
  screen = await open();
  assert.match(screen.textContent, /Guláš/);
  await tap(screen, 'Něco jiného');
  await tap(screen, 'Nabídnout jiná jídla');
  assert.deepEqual(shown(screen), [10, 11, 12]);

  // Once somebody is asked about them, they are there at once, until the dinner is left as it is.
  await tap(screen, 'Poslat');
  screen = await open();
  assert.deepEqual(shown(screen), [10, 11, 12]);
  await tap(screen, 'Nechat, jak je');
  assert.match(screen.textContent, /Guláš/);
  screen = await open();
  assert.deepEqual(shown(screen), []);
});

test('three for an evening without a dinner are the same after a reload', async () => {
  server.day = { ...server.day, meal: null, revision: 0 };
  assert.deepEqual(shown(await open()), [10, 11, 12]);
  assert.deepEqual(shown(await open()), [10, 11, 12]);
  // The other phone planned something meanwhile.
  server.day = { ...server.day, meal: GOULASH, revision: 1 };
  const screen = await open();
  await tap(screen, 'Něco jiného');
  await tap(screen, 'Nabídnout jiná jídla');
  assert.deepEqual(shown(screen), [13, 14, 15]);
});

test('whoever opens the screen sees what tonight stands in for', async () => {
  server.day = { ...server.day, meal: meal(2, 'Omeleta'), revision: 4 };
  server.waiting = { meal: GOULASH, moved_to: '2027-01-07' };
  const screen = await open();
  assert.match(plain(screen.textContent), /Guláš: přesunuto na čtvrtek 7. 1./);
  assert.equal(visible(screen, 'Vrátit').length, 1);
  await tonightAgain();
  assert.equal(visible(screen, 'Vrátit').length, 1);
  server.waiting = null;
  assert.equal(button(await open(), 'Vrátit'), undefined);
});

test('right after a hurry it can be taken back', async () => {
  const screen = await open();
  await tap(screen, 'Něco jiného');
  await screen.all.find(({ tag, textContent }) => tag === 'button' && textContent.startsWith('Nestíháme')).tap();
  assert.match(plain(screen.textContent), /Omeleta.*Guláš: přesunuto na čtvrtek 7. 1./);
  // It may be under the bar at the bottom.
  assert.match(plain(scrolledTo.at(-1).textContent), /Guláš: přesunuto/);
  await tap(screen, 'Vrátit');
  assert.match(plain(screen.textContent), /Guláš/);
  assert.doesNotMatch(plain(screen.textContent), /Omeleta|přesunuto/);
});

test('nobody is in a hurry where nothing is cooked', async () => {
  const swaps = [{ day: { date: '2027-01-08', meal: meal(3, 'Kari') }, missing: [], takes: [] }];
  const hurries = (screen) => /Nestíháme/.test(screen.textContent);
  server = { ...server, swaps };
  const first = await open();
  await tap(first, 'Něco jiného');
  assert.ok(hurries(first));
  // It was cooked yesterday. Whether it was can be said here only.
  server.day = { ...server.day, cooked_on: '2027-01-05' };
  const second = await open();
  assert.ok(button(second, 'Včera jsme nevařili'));
  assert.equal(second.all.some(({ textContent }) => textContent === 'Vařit'), false);
  await tap(second, 'Něco jiného');
  assert.match(second.textContent, /Kari/);
  assert.equal(hurries(second), false);
  // Nothing is planned.
  server.day = { ...server.day, cooked_on: null, meal: null, revision: 0 };
  const third = await open();
  assert.match(third.textContent, /Kari/);
  assert.equal(hurries(third), false);
});

const YESTERDAY = { kind: 'taste', date: '2027-01-05', meal_id: 5, name: 'Burrito', free: '2027-01-07' };
const LEFT = { kind: 'left', stamp: 1, foods: [[{ key: 'kure', name: 'kuře' }]] };
const visible = (screen, text) => screen.all.filter(({ tag, hidden, textContent }) => tag === 'button' && !hidden && textContent === text);

/** Yesterday they did not cook, and the dinner goes to Thursday. */
async function putOff() {
  server.question = YESTERDAY;
  const screen = await open();
  await tap(screen, 'Nakonec jsme nevařili');
  server.question = null;
  server.evening = { ...YESTERDAY, is_uncooked: true, free: null, later: '2027-01-07' };
  await tap(screen, 'Dát na čtvrtek');
  assert.match(plain(screen.textContent), /Burrito: naplánováno na čtvrtek 7. 1./);
  return screen;
}
const hurry = async (screen) => {
  await tap(screen, 'Něco jiného');
  await screen.all.find(({ tag, textContent }) => tag === 'button' && textContent.startsWith('Nestíháme')).tap();
};

test('a dinner that was put to an evening is not said to be there once it is not', async () => {
  const screen = await putOff();
  server.evening.later = null;
  await hurry(screen);
  assert.match(plain(screen.textContent), /Guláš: přesunuto na čtvrtek 7. 1./);
  assert.doesNotMatch(plain(screen.textContent), /Burrito/);
});

test('nor when it was the other phone', async () => {
  const screen = await putOff();
  await tonightAgain();
  assert.match(plain(screen.textContent), /Burrito: naplánováno/);
  // Tonight is as it was.
  server.evening.later = null;
  await tonightAgain();
  assert.match(plain(screen.textContent), /Guláš/);
  assert.doesNotMatch(plain(screen.textContent), /Burrito/);
});

test('of two answers only the last one can be taken back first', async () => {
  const screen = await putOff();
  await hurry(screen);
  assert.match(plain(screen.textContent), /Guláš: přesunuto.*Burrito: naplánováno/);
  assert.equal(visible(screen, 'Vrátit').length, 1);
  await visible(screen, 'Vrátit')[0].tap();
  assert.doesNotMatch(plain(screen.textContent), /přesunuto/);
  assert.match(plain(screen.textContent), /Burrito: naplánováno/);
  assert.equal(visible(screen, 'Vrátit').length, 1);
});

test('one question at a time', async () => {
  server.question = YESTERDAY;
  const screen = await open();
  assert.match(plain(screen.textContent), /Jaké to bylo/);
  // Food is left by the change of the plan, and it does not wait.
  server.question = LEFT;
  await hurry(screen);
  assert.match(plain(screen.textContent), /Zbylo z nákupu: kuře/);
  assert.doesNotMatch(plain(screen.textContent), /Jaké to bylo/);
});

test('nobody is asked about food while a dinner may still get an evening', async () => {
  server.question = YESTERDAY;
  const screen = await open();
  await tap(screen, 'Nakonec jsme nevařili');
  server.question = LEFT;
  await hurry(screen);
  assert.ok(button(screen, 'Dát na čtvrtek'));
  assert.doesNotMatch(plain(screen.textContent), /Zbylo/);
  await tap(screen, 'Nechat být');
  assert.match(plain(screen.textContent), /Burrito: nepočítá se jako snědené\..*Zbylo z nákupu: kuře/);
});

test('what became of tonight goes away once the other phone changes that day', async () => {
  // It came of a hurry,
  let screen = await open();
  await hurry(screen);
  await tonightAgain();
  assert.match(plain(screen.textContent), /Guláš: přesunuto na čtvrtek 7. 1./);
  server.waiting = null;
  await tonightAgain();
  assert.match(plain(screen.textContent), /Omeleta/);
  assert.doesNotMatch(plain(screen.textContent), /Guláš|Vrátit/);

  // or of two dinners that changed places.
  server.day = { ...server.day, meal: GOULASH };
  const thursday = { ...server.day, date: '2027-01-07', meal: meal(3, 'Kari') };
  server.swaps = [{ day: thursday, missing: [], takes: [] }];
  server.week = [thursday];
  screen = await open();
  await tap(screen, 'Něco jiného');
  await screen.all.find(({ tag, textContent }) => tag === 'button' && textContent.includes('Kari')).tap();
  await tonightAgain();
  assert.match(plain(screen.textContent), /Kari.*Guláš: přesunuto na čtvrtek 7. 1./);
  assert.equal(visible(screen, 'Vrátit').length, 1);
  server.week[1] = { ...server.week[1], meal: null, revision: 9 };
  await tonightAgain();
  assert.match(plain(screen.textContent), /Kari/);
  assert.doesNotMatch(plain(screen.textContent), /Guláš|Vrátit/);
});

test('a refused answer leaves what holds, with its way back', async () => {
  document.getElementById = () => ({ classList: { add() {}, remove() {} } });
  // Somebody has taken that evening.
  server.question = YESTERDAY;
  let screen = await open();
  await tap(screen, 'Nakonec jsme nevařili');
  server.question = null;
  server.evening = { ...YESTERDAY, is_uncooked: true, free: null, later: null };
  server.refuses = ({ to }) => to;
  await tap(screen, 'Dát na čtvrtek');
  assert.match(plain(screen.textContent), /Burrito: nepočítá se jako snědené/);
  assert.equal(visible(screen, 'Vrátit').length, 1);

  // They have had it since then.
  server.refuses = () => false;
  screen = await putOff();
  server.refuses = ({ kind }) => kind === 'cooked';
  await visible(screen, 'Vrátit')[0].tap();
  assert.match(plain(screen.textContent), /Burrito: naplánováno na čtvrtek/);
  assert.equal(visible(screen, 'Vrátit').length, 1);
});
