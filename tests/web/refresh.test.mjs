// The return to the app: node --test tests/web/

import assert from 'node:assert/strict';
import { mock, test } from 'node:test';

import './page.mjs';

const { onReturn } = await import('../../web/js/refresh.js');
const settled = () => new Promise((resolve) => { setImmediate(resolve); });

test('a phone that just woke up looks again until the server answers', async () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  const answers = [false, false, true, true];
  let looks = 0;
  const back = onReturn(async () => answers[looks++]);
  back();
  await settled();
  assert.equal(looks, 1);
  mock.timers.tick(2000);
  await settled();
  assert.equal(looks, 2);
  mock.timers.tick(5000);
  await settled();
  assert.equal(looks, 3);
  mock.timers.tick(60_000);
  await settled();
  assert.equal(looks, 3);

  // Nobody is there any more.
  answers[3] = false;
  back();
  await settled();
  document.hidden = true;
  mock.timers.tick(2000);
  await settled();
  assert.equal(looks, 4);
  document.hidden = false;
  mock.timers.reset();
});
