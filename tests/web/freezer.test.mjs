// "Na zítra vyndat z mrazáku" on the first screen: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { button } from './page.mjs';

const { freezerLine } = await import('../../web/js/views/freezer.js');
const { waysBack } = await import('../../web/js/ways.js');

const CHICKEN = { date: '2026-12-24', meal_id: 7, foods: [{ key: 'kurec prs', name: 'kuřecí prsa' }] };
const SALMON = { date: '2026-12-24', meal_id: 8, foods: [{ key: 'losos', name: 'losos' }] };
const TOLD = { kind: 'freezer', date: '2026-12-24', meal_id: 7, keys: ['kurec prs'] };

/** The line, and what the server is sent. */
function asked() {
  const sent = [];
  globalThis.fetch = async (path, { body }) => {
    for (const { id, ...change } of JSON.parse(body).changes ?? []) sent.push(change);
    const page = {
      monday: '2026-12-21', today: '2026-12-23', stamp: 1, items: [], offered: [], departments: [], not_put_away: [], without_ingredients: [],
    };
    return Response.json({ refused: [], ...page }, { headers: { 'Menu-Version': 'test' } });
  };
  const line = freezerLine(waysBack(document.body));
  return { sent, line, says: () => (line.element.hidden ? '' : line.element.textContent.replaceAll('\u00a0', ' ')) };
}

test('what is out is out, unless somebody takes it back', async () => {
  const { sent, line, says } = asked();
  assert.equal(says(), '');
  line.draw(CHICKEN);
  assert.equal(says(), 'Na zítra vyndat z mrazáku: kuřecí prsaVyndáno');
  await button(line.element, 'Vyndáno').tap();
  assert.equal(says(), 'Vyndáno: kuřecí prsaVrátit');
  // The server knows it by now; the way back stays.
  line.draw(null);
  assert.equal(says(), 'Vyndáno: kuřecí prsaVrátit');
  await button(line.element, 'Vrátit').tap();
  assert.equal(says(), 'Na zítra vyndat z mrazáku: kuřecí prsaVyndáno');
  assert.deepEqual(sent, [{ ...TOLD, out: true }, { ...TOLD, out: false }]);
});

test('the line follows the dinner and the other phone', async () => {
  const { line, says } = asked();
  line.draw(CHICKEN);
  await button(line.element, 'Vyndáno').tap();
  line.draw(SALMON);
  assert.equal(says(), 'Na zítra vyndat z mrazáku: lososVyndáno');
  // Taken out by the other one.
  line.draw(null);
  assert.equal(says(), '');
});
