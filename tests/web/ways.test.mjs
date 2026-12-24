import assert from 'node:assert/strict';
import { test } from 'node:test';

import { waysBack } from '../../web/js/ways.js';

const button = () => ({ hidden: false, isConnected: true });

test('only the way back from the last action is shown', () => {
  const ways = waysBack();
  const [refusal, rating] = [button(), button()];
  ways.add(refusal);
  assert.equal(refusal.hidden, false);
  ways.add(rating);
  assert.deepEqual([refusal.hidden, rating.hidden], [true, false]);
  ways.drop(rating);
  assert.equal(refusal.hidden, false);
});

test('one that was drawn over does not hide the others for good', () => {
  const ways = waysBack();
  const [rating, refusal, next] = [button(), button(), { ...button(), isConnected: false }];
  ways.add(rating);
  ways.add(refusal);
  // Drawn in place of the refusal only a moment later.
  ways.add(next);
  assert.deepEqual([rating.hidden, refusal.hidden, next.hidden], [true, true, false]);
  refusal.isConnected = false;
  next.isConnected = true;
  ways.drop(next);
  assert.equal(rating.hidden, false);
});
