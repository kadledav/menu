import { storageOf } from './storage.mjs';

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { dropEvening, keepEvening, knownEvening, knownRecipe } from '../../web/js/evening.js';

const DAY = '2026-12-24';
const recipe = { id: 7, name: 'Rizoto', steps: 'Uvařte.' };

test('the dinner of today is known without a connection, one of yesterday is not', () => {
  globalThis.localStorage = storageOf();
  assert.equal(knownEvening(DAY), null);
  keepEvening({ date: DAY, who: 'family', recipe });
  assert.equal(knownEvening(DAY).recipe.name, 'Rizoto');
  assert.equal(knownEvening(DAY).who, 'family');
  assert.equal(knownEvening('2026-12-25'), null);
  dropEvening();
  assert.equal(knownEvening(DAY), null);
});

test('its recipe is good only for the same people and day', () => {
  globalThis.localStorage = storageOf();
  keepEvening({ date: DAY, who: 'family', recipe });
  assert.deepEqual(knownRecipe('7', 'family', DAY), recipe);
  assert.equal(knownRecipe('8', 'family', DAY), null);
  assert.equal(knownRecipe('7', 'two', DAY), null);
  assert.equal(knownRecipe('7', undefined, undefined), null);
});

test('something broken or from another version is nothing', () => {
  globalThis.localStorage = storageOf();
  localStorage.setItem('menu-evening', '{');
  assert.equal(knownEvening(DAY), null);
  localStorage.setItem('menu-evening', JSON.stringify({ version: 0, date: DAY, recipe }));
  assert.equal(knownEvening(DAY), null);
  globalThis.localStorage = storageOf({ isBroken: true });
  keepEvening({ date: DAY, who: 'two', recipe });
  assert.equal(knownEvening(DAY), null);
});
