import { storageOf } from './storage.mjs';

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  anyRuns, dishesOver, dropDish, dropDishes, isCalledOff, isOverNow, keepDish, left, newDish, openDish, running, startedDish,
  stove, timedDishes, timesOf, withTimer, withoutTimer,
} from '../../web/js/cooking.js';

const NOW = Date.UTC(2026, 11, 24, 17);
const MINUTE = 60_000;
const soup = (address = '#/varit/1') => newDish({ id: 1, name: 'Polévka', steps: 'Uvař.' }, address);

test('a dish goes on where it was, also after hours, but not the next evening', () => {
  dropDishes();
  assert.equal(openDish(1, NOW), null);
  keepDish({ ...soup(), step: 3 }, NOW);
  assert.equal(openDish(1, NOW + 5 * 60 * MINUTE).step, 3);
  assert.equal(openDish(2, NOW), null);
  assert.equal(openDish(1, NOW + 20 * 60 * MINUTE), null);
});

test('two dishes at once do not mix', () => {
  dropDishes();
  keepDish(soup(), NOW);
  keepDish({ ...newDish({ id: 2 }, '#/varit/2'), step: 1 }, NOW + 1);
  assert.equal(openDish(1, NOW).step, 0);
  assert.equal(stove(NOW + 2), '#/varit/2');
  dropDish(2, NOW + 2);
  assert.equal(stove(NOW + 2), '#/varit/1');
});

test('the app returns to the stove only for a while and never against the will', () => {
  dropDishes();
  assert.equal(stove(NOW), null);
  keepDish(soup(), NOW);
  assert.equal(stove(NOW + 20 * MINUTE), '#/varit/1');
  assert.equal(stove(NOW + 40 * MINUTE), null);
  const roast = withTimer(soup(), 90, NOW);
  keepDish(roast, NOW);
  assert.equal(stove(NOW + 80 * MINUTE), '#/varit/1');
  keepDish({ ...roast, away: true }, NOW);
  assert.equal(stove(NOW + MINUTE), null);
  assert.equal(openDish(1, NOW + MINUTE).timers.length, 1);
});

test('nobody returns to a dinner that was called off', () => {
  const address = '#/varit/1/two/2026-12-24';
  const today = (meal, date = '2026-12-24') => ({ date, meal });
  assert.equal(isCalledOff(address, today({ id: 1 })), false);
  assert.equal(isCalledOff(address, today(null)), true);
  assert.equal(isCalledOff(address, today({ id: 2 })), true);
  // After midnight, and a recipe that is cooked without any plan.
  assert.equal(isCalledOff(address, today(null, '2026-12-25')), false);
  assert.equal(isCalledOff('#/varit/1', today(null)), false);
});

test('times count by the clock', () => {
  const two = withTimer(withTimer(soup(), 20, NOW), 5, NOW);
  assert.deepEqual(two.timers.map(({ end }) => end), [NOW + 20 * MINUTE, NOW + 5 * MINUTE]);
  assert.deepEqual(withoutTimer(two, two.timers[0]).timers, [two.timers[1]]);
  assert.equal(left(NOW + 20 * MINUTE, NOW), '20:00');
  assert.equal(left(NOW + 90 * MINUTE, NOW), '1:30:00');
  assert.equal(left(NOW + 5_000, NOW), '0:05');
  assert.equal(left(NOW, NOW), null);
});

test('what still runs is known, and the end is told once, only when it is just now', () => {
  const two = withTimer(withTimer(soup(), 20, NOW), 5, NOW);
  assert.equal(running(two, NOW).length, 2);
  assert.deepEqual(running(two, NOW + 5 * MINUTE).map(({ minutes }) => minutes), [20]);
  assert.equal(running(two, NOW + 20 * MINUTE).length, 0);
  const end = NOW + 5 * MINUTE;
  assert.equal(isOverNow(two, end - 500, end - 1), false);
  assert.equal(isOverNow(two, end - 1, end + 499), true);
  assert.equal(isOverNow(two, end + 499, end + 999), false);
  // The phone was locked meanwhile.
  assert.equal(isOverNow(two, end - 500, end + MINUTE), false);
});

test('what somebody is in the middle of is found, also when it was closed', () => {
  dropDishes();
  keepDish(soup(), NOW);
  assert.equal(startedDish(NOW), null);
  keepDish({ ...newDish({ id: 2 }, '#/varit/2'), step: 2, away: true }, NOW + 1);
  assert.equal(startedDish(NOW + 2).address, '#/varit/2');
  keepDish(withTimer(soup(), 10, NOW), NOW + 3);
  assert.equal(startedDish(NOW + 4).address, '#/varit/1');
  assert.equal(startedDish(NOW + 20 * 60 * MINUTE), null);
});

test('times go on when the dish is closed, whichever it is', () => {
  dropDishes();
  assert.equal(anyRuns(NOW), false);
  keepDish({ ...withTimer(withTimer(soup(), 20, NOW), 5, NOW), away: true }, NOW);
  keepDish({ ...newDish({ id: 2 }, '#/varit/2'), step: 2 }, NOW + 1);
  const end = NOW + 5 * MINUTE;
  assert.equal(anyRuns(end), true);
  assert.deepEqual(dishesOver(end - 500, end - 1), []);
  assert.deepEqual(dishesOver(end - 1, end + 499).map(({ meal }) => meal), [1]);
  // Nobody looked for a minute: it is told all the same, but once and not hours later.
  assert.deepEqual(dishesOver(end - 500, end + MINUTE).map(({ meal }) => meal), [1]);
  assert.deepEqual(dishesOver(end + 499, end + MINUTE), []);
  assert.deepEqual(dishesOver(end - 500, end + 60 * MINUTE), []);
  assert.deepEqual(timedDishes(end).map(({ meal }) => meal), [1]);
  assert.deepEqual(timesOf(openDish(1, NOW), NOW), { rest: '5:00', isOver: false });
  assert.deepEqual(timesOf(openDish(1, NOW), end), { rest: '15:00', isOver: true });
  // Nobody needs to hear of it an hour later.
  assert.deepEqual(timesOf(openDish(1, NOW), NOW + 80 * MINUTE), { rest: null, isOver: false });
  assert.deepEqual(timedDishes(NOW + 80 * MINUTE), []);
  assert.equal(anyRuns(NOW + 80 * MINUTE), false);
});

test('what another tab dropped is gone here too, and what cannot be stored lasts with the page', () => {
  const before = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  const storage = storageOf();
  Object.defineProperty(globalThis, 'localStorage', { value: storage, configurable: true, writable: true });
  try {
    keepDish(soup(), NOW);
    storage.removeItem('menu-cooking');
    assert.equal(openDish(1, NOW), null);
    storage.isBroken = true;
    keepDish({ ...soup(), step: 2 }, NOW);
    assert.equal(openDish(1, NOW).step, 2);
    dropDishes();
    assert.equal(openDish(1, NOW), null);
  } finally {
    if (before) Object.defineProperty(globalThis, 'localStorage', before);
    else delete globalThis.localStorage;
  }
});
