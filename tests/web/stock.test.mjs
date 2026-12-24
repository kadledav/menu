import assert from 'node:assert/strict';
import { test } from 'node:test';

import { inOrderOf, markedFirst } from '../../web/js/stock.js';

const food = (id, isMarked = false) => ({ id, use_up: isMarked });
const ids = (foods) => foods.map(({ id }) => id);

test('what is to be used up goes first', () => {
  assert.deepEqual(ids(markedFirst([food(1), food(2, true), food(3), food(4, true)])), [2, 4, 1, 3]);
  assert.deepEqual(markedFirst([]), []);
});

test('rows stay where they are while somebody marks them', () => {
  const shown = markedFirst([food(1), food(2, true), food(3)]);
  assert.deepEqual(ids(inOrderOf(shown, [food(1), food(2), food(3, true)])), [2, 1, 3]);
  assert.deepEqual(ids(inOrderOf(shown, [food(1), food(9), food(3)])), [1, 3, 9]);
  assert.deepEqual(ids(inOrderOf([], [food(3), food(1)])), [3, 1]);
});
