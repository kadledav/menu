import assert from 'node:assert/strict';
import { test } from 'node:test';

import { forgetPlaces, keepWords, leave, placeOf } from '../../web/js/place.js';

const NOW = Date.UTC(2026, 11, 24, 17);
const placed = (address, now = NOW) => {
  const { y, words } = placeOf(address, now);
  return [y, words];
};

test('back from a recipe the search and the place are there again', () => {
  forgetPlaces();
  assert.deepEqual(placed('jidla'), [0, '']);
  keepWords('jidla', 'kuře');
  leave('jidla', 'jidla/5', 840, NOW);
  leave('jidla/5', 'jidla/5/upravit', 10, NOW);
  leave('jidla/5', 'varit/5', 10, NOW);
  assert.deepEqual(placed('jidla'), [840, 'kuře']);
  // Once more from there, without touching the search.
  keepWords('jidla', 'kuře');
  leave('jidla', 'jidla/7', 200, NOW);
  assert.deepEqual(placed('jidla'), [200, 'kuře']);
});

test('so it is with a recipe opened from another screen, and they do not mix', () => {
  forgetPlaces();
  keepWords('jidla', 'ryba');
  leave('jidla', 'jidla/5', 300, NOW);
  leave('jidla/5', 'tyden/2026-12-28', 0, NOW);
  leave('tyden/2026-12-28', 'jidla/9/two/2026-12-29', 120, NOW);
  assert.deepEqual(placed('tyden/2026-12-28'), [120, '']);
  assert.deepEqual(placed('tyden'), [0, '']);
  assert.deepEqual(placed('jidla'), [300, 'ryba']);
  leave('', 'varit/9/two/2026-12-24', 60, NOW);
  assert.deepEqual(placed(''), [60, '']);
});

test('a screen left for another one starts from its top, and so it does after a while', () => {
  forgetPlaces();
  keepWords('jidla', 'kuře');
  leave('jidla', 'jidla/5', 840, NOW);
  leave('jidla/5', 'jidla', 0, NOW);
  keepWords('jidla', 'kuře');
  leave('jidla', 'tyden', 500, NOW);
  assert.deepEqual(placed('jidla'), [0, '']);
  leave('nakup', 'jidla/5/upravit', 640, NOW);
  assert.deepEqual(placed('nakup', NOW + 29 * 60_000), [640, '']);
  assert.deepEqual(placed('nakup', NOW + 31 * 60_000), [0, '']);
});
