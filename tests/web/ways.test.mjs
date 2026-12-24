import assert from 'node:assert/strict';
import { test } from 'node:test';

import { waysBack } from '../../web/js/ways.js';

const button = () => ({ hidden: false, isDrawn: true });
const SCREEN = { contains: ({ isDrawn }) => isDrawn };

test('only the way back from the last action is shown', () => {
  const ways = waysBack(SCREEN);
  const [refusal, rating] = [button(), button()];
  ways.add(refusal);
  assert.equal(refusal.hidden, false);
  ways.add(rating);
  assert.deepEqual([refusal.hidden, rating.hidden], [true, false]);
  ways.drop(rating);
  assert.equal(refusal.hidden, false);
});

test('one that was drawn over does not hide the others for good', () => {
  const ways = waysBack(SCREEN);
  const [rating, refusal, next] = [button(), button(), { ...button(), isDrawn: false }];
  ways.add(rating);
  ways.add(refusal);
  // Drawn in place of the refusal only a moment later.
  ways.add(next);
  assert.deepEqual([rating.hidden, refusal.hidden, next.hidden], [true, true, false]);
  refusal.isDrawn = false;
  next.isDrawn = true;
  ways.drop(next);
  assert.equal(rating.hidden, false);
});

test('one that is drawn again counts again', () => {
  const ways = waysBack(SCREEN);
  const [answer, hurry] = [button(), { ...button(), isDrawn: false }];
  ways.add(answer);
  // Something else is on the screen, and then both of them.
  answer.isDrawn = false;
  ways.add(hurry);
  Object.assign(answer, { isDrawn: true });
  Object.assign(hurry, { isDrawn: true });
  ways.drawn();
  assert.deepEqual([answer.hidden, hurry.hidden], [true, false]);
  hurry.isDrawn = false;
  ways.drawn();
  assert.equal(answer.hidden, false);
});
