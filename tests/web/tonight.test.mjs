// What the screen Dnes remembers: node --test tests/web/

import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';

import { button, scrolledTo } from './page.mjs';
import { storageOf } from './storage.mjs';

globalThis.localStorage = storageOf();
globalThis.scrollTo = () => {};
Object.assign(document, { querySelector: () => null, querySelectorAll: () => [] });
Object.defineProperty(globalThis, 'navigator', { value: { share: async () => {} }, configurable: true });
// The looks at the server every 15 seconds happen when a test says so.
const looks = [];
globalThis.setInterval = (look) => looks.push(look);
// The notice, and no open sheet.
const said = { parentElement: document.body, classList: { add() {}, remove() {} } };
document.getElementById = () => said;
const { Conflict } = await import('../../web/js/api.js');
const { shop } = await import('../../web/js/shop.js');
const { unsureOf } = await import('../../web/js/views/meatless.js');
const { tonight, tonightAgain } = await import('../../web/js/views/tonight.js');

const TODAY = '2027-01-06';
const START = { today: TODAY, monday: '2027-01-04', meal_count: 9, tip_count: 0, portions: { two: 2, family: 3 }, settings: { adults: 2, children: 2, child_eats_whole: false } };
const meal = (id, name) => ({ id, name, minutes: 20, photo: null, revision: 1, tip: false });
const GOULASH = meal(1, 'Guláš');
const plain = (text) => text.replaceAll('\u00a0', ' ');

/**
 * The server with this plan for today and what both phones offer. Each three it brings are
 * other ones.
 */
let server;

globalThis.fetch = async (path, { method, body } = {}) => {
  if (server.isOffline) throw new TypeError('offline');
  const asked = body && JSON.parse(body);
  const { day } = server;
  const offered = (ids) => ids.map((id) => ({ meal: meal(id, `Jídlo ${id}!`), ingredients: 1, missing: [], takes: [] }));
  const isOpen = (now) => now?.revision === day.revision && Boolean(now.isMeatless) === Boolean(day.is_meatless);
  const three = isOpen(server.three) ? server.three : null;
  const view = (now) => now && {
    number: now.number, is_sent: now.isSent, who: now.who, max_minutes: null, prefer_at_home: false, use_up: false, new_dishes: false, offers: offered(now.meals),
  };
  const refuse = (message) => ({ refused: message });
  const plan = (now) => {
    server.day = { ...day, meal: now, revision: day.revision + 1 };
    return { ...server.day, undo: [day], moved: [] };
  };
  const answer = () => {
    server.asked.push(`${method} ${path}`);
    if (path === '/api/today') return { day, eaters: 'family', question: server.question, yesterday: server.yesterday, max_minutes: null, waiting: server.waiting, three: three && { number: three.number, is_sent: three.isSent } };
    if (path === '/api/evening/2027-01-05') return server.evening;
    if (path === '/api/shopping/changes') {
      server.accepts?.();
      for (const { kind, is_on: isOn } of asked.changes.filter(({ kind }) => kind === 'meatless')) {
        server.said = [...server.said ?? [], [kind, isOn]];
        server.day = { ...server.day, is_meatless: isOn, clash: isOn && server.day.meal ? server.clash : null };
      }
      return {
        monday: START.monday, today: TODAY, stamp: 1,
        refused: asked.changes.filter(server.refuses).map(({ id }) => ({ id, message: 'Mezitím je to jinak.' })), items: [], offered: [], departments: [], not_put_away: [], without_ingredients: [],
      };
    }
    if (path === '/api/week/2027-01-04') return server.week ?? [day];
    if (path.startsWith('/api/week/')) return [];
    if (path === '/api/move') {
      const [thursday] = server.week;
      server.day = { ...day, meal: thursday.meal, revision: day.revision + 1 };
      server.week = [server.day, { ...thursday, meal: day.meal, revision: thursday.revision + 1 }];
      return { undo: server.week.map(({ date, revision }) => ({ date, revision })), moved: server.moved ?? [] };
    }
    if (path === '/api/today/swaps') return server.swaps ?? [];
    if (path === '/api/pantry') return [];
    if (/^\/api\/meals\/\d+\/kids$/.test(path)) return { revision: 2 };
    if (path.startsWith('/api/meals/')) return { ...day.meal, portions: 3, missing: [], scaled: [], steps: '', unsure_foods: server.unsure };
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
    if (path === '/api/today/three' && method === 'GET') return view(three);
    if (path === '/api/today/three') {
      if (three && three.number !== asked.instead_of) return { three: view(three), is_others: true };
      server.dealt += 1;
      const first = 7 + 3 * server.dealt;
      server.three = {
        number: server.dealt, revision: day.revision, isMeatless: day.is_meatless, who: asked.who, isSent: asked.is_sent,
        meals: asked.meals ?? [first, first + 1, first + 2].slice(0, server.most),
      };
      return { three: view(server.three), is_others: false };
    }
    if (path === '/api/today/three/sent') {
      three.isSent = true;
      return null;
    }
    if (path === '/api/today/three/close') {
      if (three?.number === asked.number) server.three = null;
      return null;
    }
    if (path === '/api/today/three/none') return { date: TODAY };
    if (path === '/api/today/three/back') return null;
    if (path === `/api/day/${TODAY}`) {
      if (asked.of_three && !three?.meals.includes(asked.meal_id)) return refuse('Už se nenabízí.');
      return plan(asked.meal_id && meal(asked.meal_id, `Jídlo ${asked.meal_id}!`));
    }
    if (path === '/api/today/rest') {
      if (asked.on.revision !== day.revision) return refuse('Mezitím změněno.');
      const moved = day.meal ? [{ meal_id: day.meal.id, name: day.meal.name, again: false, to: '2027-01-07', people: { who: 'family', portions: 6 } }] : [];
      return { ...plan(meal(asked.meal_id, 'Kari')), moved };
    }
    if (path === '/api/undo') {
      server.undone = [...server.undone ?? [], asked.days];
      return plan(asked.days[0].meal);
    }
    if (path === '/api/suggest') return { suggestion: null };
    if (path.startsWith('/api/refusals/')) return { date: TODAY, only_workdays: false };
    throw new Error(`${method} ${path}`);
  };
  const said = answer();
  const isRefused = typeof said?.refused === 'string';
  return Response.json(isRefused ? { message: said.refused } : said, { status: isRefused ? 409 : 200, headers: { 'Menu-Version': '1' } });
};

/** The clock of the page. */
let now;
performance.now = () => now;
const look = async (index) => {
  await looks[index]();
  now += 5000;
};
/** As the page does it: what is drawn is shown only then. The one before is another phone. */
const open = async () => {
  const screen = await tonight(START);
  document.body.append(screen);
  return screen;
};
const tap = (screen, text) => {
  const found = screen.all.find((element) => element.tag === 'button' && plain(element.textContent) === text);
  assert.ok(found, `${text} in ${plain(screen.textContent)}`);
  return found.tap();
};
const shown = (screen) => [...plain(screen.textContent).matchAll(/Jídlo (\d+)!/g)].map(([, id]) => Number(id));

beforeEach(() => {
  document.getElementById = () => said;
  localStorage.kept.clear();
  document.body.replaceChildren();
  server = {
    day: { date: TODAY, who: 'family', meal: GOULASH, revision: 1, portions: null }, waiting: null, three: null, dealt: 0, asked: [],
    question: null, evening: null, refuses: () => false,
  };
  looks.length = 0;
  now = 10_000;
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

const EMPTY = { date: TODAY, who: 'family', meal: null, revision: 0, portions: null };
const plate = (screen, id) => screen.all.find(({ tag, textContent }) => tag === 'button' && textContent.includes(`Jídlo ${id}!`));

test('both phones have the same three for an evening without a dinner', async () => {
  server.day = EMPTY;
  const [one, other] = [await open(), await open()];
  assert.deepEqual([one, other].map(shown), [[10, 11, 12], [10, 11, 12]]);

  // New ones replace the old for both.
  await tap(one, 'Nic z toho');
  assert.deepEqual(shown(one), [13, 14, 15]);
  await looks[1]();
  assert.deepEqual(shown(other), [13, 14, 15]);
  // A finger that was on its way plans nothing.
  await plate(other, 14).tap();
  assert.equal(server.day.meal, null);
  now += 1000;
  // Back for both, too.
  await tap(one, 'Vrátit');
  assert.deepEqual(shown(one), [10, 11, 12]);
  // This phone did not look yet, and that dish is not offered any more.
  await assert.rejects(plate(other, 14).tap(), /nenabízí/);
  assert.equal(server.day.meal, null);
  await look(1);
  assert.deepEqual(shown(other), [10, 11, 12]);

  await plate(other, 11).tap();
  assert.equal(server.day.meal.id, 11);
  await look(0);
  assert.deepEqual(shown(one), [11]);
  assert.ok(button(one, 'Přesunout'));
  // Taken back, they are there for both again.
  await tap(other, 'Vrátit');
  assert.deepEqual(shown(other), [10, 11, 12]);
  await tonightAgain();
  assert.deepEqual(shown(await open()), [10, 11, 12]);
});

test('who said "nothing of it" at the same moment gets what the other one got', async () => {
  server.day = EMPTY;
  const [one, other] = [await open(), await open()];
  await tap(one, 'Nic z toho');
  await tap(other, 'Nic z toho');
  assert.deepEqual([one, other].map(shown), [[13, 14, 15], [13, 14, 15]]);
});

test('a look does not wait for another one, but for what is being changed', async () => {
  server.day = EMPTY;
  const [one, other] = [await open(), await open()];
  await tap(one, 'Nic z toho');
  // The app was opened again just when its time to look came.
  await Promise.all([looks[1](), looks[1]()]);
  assert.deepEqual(shown(other), [13, 14, 15]);
  now += 1000;
  await tap(one, 'Nic z toho');
  await Promise.all([plate(other, 14).tap().catch(() => {}), looks[1]()]);
  assert.equal(server.day.meal, null);
});

test('without a connection the three stay and nothing is planned', async () => {
  server.day = EMPTY;
  const screen = await open();
  server.isOffline = true;
  await look(0);
  await assert.rejects(plate(screen, 11).tap(), /Server neodpovídá/);
  await assert.rejects(tap(screen, 'Nic z toho'), /Server neodpovídá/);
  await tap(screen, 'Poslat');
  assert.deepEqual(shown(screen), [10, 11, 12]);
  server.isOffline = false;
  assert.equal(server.three.isSent, false);
  // The server hears of the question the next time.
  await open();
  assert.equal(server.three.isSent, true);
});

test('a planned dinner gives way only to what was sent', async () => {
  const [one, other] = [await open(), await open()];
  await tap(one, 'Něco jiného');
  await tap(one, 'Nabídnout jiná jídla');
  await tonightAgain();
  assert.match(other.textContent, /Guláš/);
  assert.deepEqual(shown(other), []);
  await tap(one, 'Poslat');
  // `tonightAgain` belongs to the screen that was opened last.
  await tonightAgain();
  assert.deepEqual(shown(other), [10, 11, 12]);
  await tap(other, 'Nechat, jak je');
  assert.match(other.textContent, /Guláš/);
  // The first phone hears that nobody is asked any more, and stays with the dinner.
  await look(0);
  assert.deepEqual(shown(one), []);
  assert.match(one.textContent, /Guláš/);
});

test('a page looks at the server only with the three on it', async () => {
  const screen = await open();
  server.asked = [];
  await look(0);
  assert.deepEqual(server.asked, []);
  await tap(screen, 'Něco jiného');
  await tap(screen, 'Nabídnout jiná jídla');
  server.asked = [];
  await look(0);
  assert.deepEqual(server.asked, ['GET /api/today']);
  await tap(screen, 'Po jednom');
  server.asked = [];
  await look(0);
  assert.deepEqual(server.asked, []);
});

test('a page left open past midnight is loaded again, not kept with the date of yesterday', async () => {
  server.day = EMPTY;
  const screen = await open();
  assert.deepEqual(shown(screen), [10, 11, 12]);
  // Nothing is known of the new day, and its three have the same number.
  server.day = { ...EMPTY, date: '2027-01-07' };
  await assert.rejects(looks[0](), (error) => error instanceof Conflict && /nový den/.test(error.message));
});

test('the dinners of this week can be had also when the three were there first', async () => {
  server = { ...server, day: EMPTY, swaps: [{ day: { date: '2027-01-08', meal: meal(3, 'Kari') }, missing: [], takes: [] }] };
  const first = await open();
  assert.match(first.textContent, /Kari/);
  await tap(first, 'Nabídnout jiná jídla');
  const second = await open();
  assert.deepEqual(shown(second), [10, 11, 12]);
  await tap(second, 'Z plánu');
  assert.match(second.textContent, /Kari/);
  await tap(second, 'Nabídnout jiná jídla');
  assert.deepEqual(shown(second), [10, 11, 12]);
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

/** The sheet, to be answered as soon as it is there. */
const inSheet = async (screen, opener, text) => {
  const opened = tap(screen, opener);
  await new Promise((resolve) => { setTimeout(resolve, 5); });
  const dialog = document.body.children.findLast(({ tag }) => tag === 'dialog');
  dialog.close = () => dialog.listeners.close();
  await dialog.all.find((element) => element.tag === 'button' && element.textContent.startsWith(text)).tap();
  await opened;
};

test('what was left of yesterday is had tonight with one tap, and taken back', async () => {
  const yesterday = { date: '2027-01-05', meal_id: 3, name: 'Kari', tonight: { revision: 1, has_rest: true } };
  server.yesterday = yesterday;
  const planned = await open();
  await tap(planned, 'Něco jiného');
  await inSheet(planned, 'VčeraKariZbylo, nebo se nevařilo', 'Zbylo nám');
  assert.match(plain(planned.textContent), /Kari.*Guláš: přesunuto na čtvrtek 7\. 1\. pro rodinu, 6 porcí/);
  await tap(planned, 'Vrátit');
  assert.match(planned.textContent, /Guláš/);
  assert.doesNotMatch(planned.textContent, /Kari/);

  // While nothing is planned: the three come back for both.
  server = { ...server, day: EMPTY, three: null, dealt: 0 };
  const empty = await open();
  await inSheet(empty, 'Včerejší', 'Zbylo nám');
  assert.match(plain(empty.textContent), /Kari.*Večeře je vybraná\./);
  await tap(empty, 'Vrátit');
  assert.deepEqual(shown(empty), [10, 11, 12]);
  assert.deepEqual(shown(await open()), [10, 11, 12]);
  server.yesterday = null;
  assert.equal(button(await open(), 'Včerejší'), undefined);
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
  server.evening = { ...YESTERDAY, is_uncooked: true, later: null };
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

/** Yesterday was Kari, tonight is Goulash; they did not cook it and have it tonight, from the sheet. */
async function haveKari() {
  const yesterday = { date: '2027-01-05', meal_id: 3, name: 'Kari', free: null, tonight: { revision: 1, has_rest: false } };
  const moved = [{ meal_id: 1, name: 'Guláš', again: false, to: '2027-01-07' }];
  server.yesterday = yesterday;
  server.accepts = () => {
    server.day = { ...server.day, meal: meal(3, 'Kari'), revision: 2 };
    server.evening = { ...yesterday, is_uncooked: true, later: TODAY, moved, tonight: null };
  };
  const screen = await open();
  await tap(screen, 'Něco jiného');
  await inSheet(screen, 'VčeraKariZbylo, nebo se nevařilo', 'Nevařili jsme');
  assert.match(plain(screen.textContent), /Kari.*Guláš: přesunuto na čtvrtek 7\. 1\./);
  return screen;
}

test('where the dinner of tonight went is not said once the other phone moves it on', async () => {
  const screen = await haveKari();
  await tonightAgain();
  assert.match(plain(screen.textContent), /Guláš: přesunuto/);
  assert.equal(visible(screen, 'Vrátit').length, 1);
  server.evening = { ...server.evening, moved: [] };
  await tonightAgain();
  assert.match(plain(screen.textContent), /Kari/);
  assert.doesNotMatch(plain(screen.textContent), /Guláš|Vrátit/);
});

test('nor under the offers', async () => {
  const screen = await haveKari();
  await tap(screen, 'Něco jiného');
  assert.match(plain(screen.textContent), /Co místo toho.*Guláš: přesunuto/);
  await tap(screen, 'Nabídnout jiná jídla');
  await look(0);
  assert.match(plain(screen.textContent), /Jídlo 10!.*Guláš: přesunuto/);
  server.evening = { ...server.evening, moved: [] };
  await look(0);
  assert.deepEqual(shown(screen), [10, 11, 12]);
  assert.doesNotMatch(plain(screen.textContent), /Guláš/);
});

test('yesterday had tonight is told by one line, and the question about it goes', async () => {
  server.question = YESTERDAY;
  server.evening = { ...YESTERDAY, is_uncooked: true, later: null, tonight: { revision: 1, has_rest: false } };
  server.yesterday = { ...YESTERDAY, tonight: { revision: 1, has_rest: false } };
  const screen = await open();
  await tap(screen, 'Nakonec jsme nevařili');
  server.question = null;
  server.accepts = () => {
    server.day = { ...server.day, meal: meal(5, 'Burrito'), revision: 2 };
    server.evening = { ...server.evening, later: TODAY, moved: [{ meal_id: 1, name: 'Guláš', again: false, to: '2027-01-07' }] };
  };
  await tap(screen, 'Něco jiného');
  await inSheet(screen, 'VčeraBurritoZbylo, nebo se nevařilo', 'Nevařili jsme');
  assert.match(plain(screen.textContent), /Guláš: přesunuto na čtvrtek/);
  assert.doesNotMatch(plain(screen.textContent), /Burrito:/);
  assert.equal(visible(screen, 'Vrátit').length, 1);
});

test('a dinner put off without a connection is said to be planned once that was sent', async () => {
  server.question = YESTERDAY;
  const screen = await open();
  server.evening = { ...YESTERDAY, is_uncooked: true, later: null };
  await tap(screen, 'Nakonec jsme nevařili');
  server.isOffline = true;
  await tap(screen, 'Dát na čtvrtek');
  await look(0);
  assert.match(plain(screen.textContent), /Burrito: naplánuje se na čtvrtek 7\. 1\., až bude spojení\./);
  server.isOffline = false;
  server.question = null;
  server.evening = { ...server.evening, free: null, later: '2027-01-07', moved: [] };
  await shop.sync();
  await look(0);
  assert.match(plain(screen.textContent), /Burrito: naplánováno na čtvrtek 7\. 1\./);
  assert.equal(visible(screen, 'Vrátit').length, 1);
});

/** In the sheet of the evening; `change` does something else there as well. */
const tick = async (screen, change = () => {}) => {
  const opened = screen.all.find((element) => element.getAttribute('class') === 'eaters').tap();
  await new Promise((resolve) => { setTimeout(resolve, 5); });
  const dialog = document.body.children.findLast(({ tag }) => tag === 'dialog');
  dialog.close = () => dialog.listeners.close();
  const box = dialog.all.find((element) => element.tag === 'label' && element.textContent === 'Bez masa').children[0];
  box.checked = !box.checked;
  change(dialog);
  await dialog.all.find(({ tag }) => tag === 'form').listeners.submit({ preventDefault() {} });
  await opened;
};
const CLASH = /Má být bez masa, ale tohle jídlo maso má\./;

test('an evening without meat leaves the planned dinner, says so and offers another', async () => {
  Object.assign(server, { day: { ...EMPTY, meal: GOULASH, is_meatless: false }, clash: 'yes' });
  const screen = await open();
  const other = await open();
  server.asked = [];
  await tick(screen);
  // Nothing else is sent: the dinner stays as it is.
  assert.deepEqual(server.asked.filter((asked) => asked.startsWith('PUT')), []);
  assert.deepEqual(server.said, [['meatless', true]]);
  assert.match(plain(screen.textContent), /Guláš.*Má být bez masa, ale tohle jídlo maso má\..*Dnešek: bez masa/);
  // The other phone sees it once somebody looks at it.
  await tonightAgain();
  assert.match(plain(other.textContent), CLASH);

  await tap(screen, 'Vrátit');
  assert.deepEqual(server.said.at(-1), ['meatless', false]);
  assert.doesNotMatch(plain(screen.textContent), CLASH);

  await tick(screen);
  await tap(screen, 'Vybrat bez masa');
  assert.equal(shown(screen).length, 3);
  assert.match(plain(screen.textContent), /Celá rodina, bez masa/);
  assert.equal(server.day.meal.id, GOULASH.id);
});

test('nobody knows of a dinner without ingredients', async () => {
  server.day = { ...EMPTY, meal: GOULASH, is_meatless: true, clash: 'unknown' };
  assert.match(plain((await open()).textContent), /u tohohle jídla to není jisté\./);
});

test('the foods to blame are named, so that they can be put right', async () => {
  Object.assign(server, { day: { ...EMPTY, meal: GOULASH, is_meatless: true, clash: 'unknown' }, unsure: ['nudličky', 'pizza'] });
  assert.match(plain((await open()).textContent), /u tohohle jídla to není jisté: nudličky, pizza\./);
  assert.equal(plain(unsureOf({ unsure_foods: ['nudličky'] })), 'Jestli je bez masa, není jisté: nudličky');
  assert.equal(unsureOf({ unsure_foods: [] }), null);
  // A recipe this phone kept from before does not say.
  assert.equal(unsureOf({}), null);
});

test('before anything is planned both phones offer dinners without meat at once', async () => {
  Object.assign(server, { day: { ...EMPTY, is_meatless: false }, most: 2 });
  const first = await open();
  const second = await open();
  const before = shown(second);
  assert.doesNotMatch(plain(first.textContent), /bez masa/);
  await tap(first, 'Celá rodina');
  await tap(first, 'Bez masa');
  const without = shown(first);
  assert.notDeepEqual(without, before);
  assert.match(plain(first.textContent), /Celá rodina, bez masa.*Víc takových jídel bez masa v seznamu není\./);
  await look(looks.length - 1);
  assert.deepEqual(shown(second), without);
  assert.match(plain(second.textContent), /Celá rodina, bez masa/);

  await tap(first, 'Vrátit');
  assert.equal(server.day.is_meatless, false);
  assert.doesNotMatch(plain(first.textContent), /bez masa/);
});

test('without a connection it waits in the phone and shows once it is sent', async () => {
  Object.assign(server, { day: { ...EMPTY, meal: GOULASH, is_meatless: false }, clash: 'yes' });
  const screen = await open();
  server.isOffline = true;
  await tick(screen);
  assert.match(plain(said.textContent), /Odpověď je v telefonu/);
  assert.match(screen.textContent, /Guláš/);
  server.isOffline = false;
  await shop.sync();
  assert.deepEqual(server.said, [['meatless', true]]);
  await look(looks.length - 1);
  assert.match(plain(screen.textContent), CLASH);
});

test('a dinner moved by hand says who it is for, when the evening takes them over', async () => {
  const thursday = { date: '2027-01-07', who: 'family', meal: null, revision: 0, portions: null };
  const lineFor = async (people) => {
    const day = { ...EMPTY, who: 'two', meal: GOULASH };
    Object.assign(server, { day, week: [thursday], moved: [{ meal_id: 1, name: 'Guláš', again: false, to: thursday.date, people }] });
    const screen = await open();
    await inSheet(screen, 'Přesunout', 'Dnes nevaříme');
    return plain(screen.textContent);
  };
  assert.match(await lineFor({ who: 'two', portions: null }), /Guláš: na čtvrtek 7\. 1\. pro dva/);
  assert.match(await lineFor(undefined), /Guláš: na čtvrtek 7\. 1\.(?! pro)/);
});

test('the last dish can be turned down after all three were', async () => {
  for (const [most, before, answer] of [[1, [], 'Něco jiného'], [1, [], 'Děti to nejedí'], [3, ['Po jednom'], 'Něco jiného'], [3, ['Po jednom'], 'Děti to nejedí']]) {
    Object.assign(server, { day: { ...EMPTY, is_meatless: true }, three: null, dealt: 0, most: 3 });
    const screen = await open();
    server.most = most;
    await tap(screen, 'Nic z toho');
    for (const text of before) await tap(screen, text);
    const [first] = shown(screen);
    await tap(screen, answer);
    assert.ok(!shown(screen).includes(first), `${answer} of ${first}`);
  }
});

test('when nothing without meat is left, meat can be offered', async () => {
  Object.assign(server, { day: { ...EMPTY, is_meatless: true }, most: 3 });
  const screen = await open();
  server.most = 1;
  await tap(screen, 'Nic z toho');
  server.most = 0;
  await tap(screen, 'Něco jiného');
  await tap(screen, 'Nabídnout i s masem');
  assert.equal(server.day.is_meatless, false);
});

test('the people and "bez masa" saved together are taken back together', async () => {
  Object.assign(server, { day: { ...EMPTY, meal: GOULASH, is_meatless: false }, clash: 'yes' });
  const screen = await open();
  await tick(screen, (dialog) => dialog.all.find((element) => element.tag === 'button' && /Víc|\+/.test(`${element.getAttribute('aria-label')}${element.textContent}`)).tap());
  assert.ok(server.asked.some((asked) => asked.startsWith('PUT /api/day')));
  assert.match(plain(screen.textContent), /Dnešní večeře: změněno/);
  await tap(screen, 'Vrátit');
  assert.deepEqual(server.said, [['meatless', true], ['meatless', false]]);
  assert.equal(server.undone.length, 1);
});

test('once a later step is taken back, "bez masa" can still be', async () => {
  Object.assign(server, { day: { ...EMPTY, is_meatless: false }, week: null });
  const screen = await open();
  await tap(screen, 'Celá rodina');
  await tap(screen, 'Bez masa');
  now += 1000;
  await plate(screen, shown(screen)[0]).tap();
  assert.match(plain(screen.textContent), /Večeře je vybraná/);
  await tap(screen, 'Vrátit');
  assert.match(plain(screen.textContent), /Dnešek: bez masa/);
  await tap(screen, 'Vrátit');
  assert.equal(server.day.is_meatless, false);
  assert.equal(visible(screen, 'Vrátit').length, 0);
});

test('the dinner of today that is cooked for an evening without meat as well says so', async () => {
  const cooked = { ...EMPTY, meal: GOULASH, again: '2027-01-07', again_clash: 'yes' };
  server.day = cooked;
  assert.match(plain((await open()).textContent), /Zítra má být bez masa, ale tohle jídlo maso má\./);
  server.day = { ...cooked, again: '2027-01-08', again_clash: 'unknown' };
  assert.match(plain((await open()).textContent), /Pátek má být bez masa, ale u tohohle jídla to není jisté\./);
  server.day = { ...cooked, again_clash: null };
  assert.doesNotMatch(plain((await open()).textContent), /bez masa/);
});

test('a dinner changes places with an evening without meat, not with a dish without it', async () => {
  const thursday = { date: '2027-01-07', who: 'family', meal: meal(3, 'Rizoto'), is_meatless: true, revision: 1, portions: null };
  Object.assign(server, { day: { ...EMPTY, meal: GOULASH }, week: [thursday] });
  const screen = await open();
  const opened = tap(screen, 'Přesunout');
  await new Promise((resolve) => { setTimeout(resolve, 5); });
  const dialog = document.body.children.findLast(({ tag }) => tag === 'dialog');
  assert.match(plain(dialog.textContent), /prohodit: Rizoto \(večer bez masa\)/);
  dialog.listeners.close();
  await opened;
});
