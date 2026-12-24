// The question about what is always at home: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { button } from './page.mjs';

const { staplesCard } = await import('../../web/js/views/staples.js');

const FOODS = Array.from({ length: 30 }, (_, index) => `koření ${index + 1}`);

/** A card that asks about `FOODS`, and what it saves. */
function asked({ status = 204 } = {}) {
  const saved = [];
  let left = FOODS;
  globalThis.fetch = async (path, { body }) => {
    const answer = JSON.parse(body);
    saved.push(answer);
    if (status === 204) left = left.filter((name) => !answer.asked.includes(name));
    return new Response(status === 204 ? null : '{}', { status, headers: { 'Menu-Version': 'test' } });
  };
  // The list is drawn again a while after it came, when no finger is near.
  const card = staplesCard(async () => {});
  card.draw(left);
  return { card, saved, redraw: () => card.draw(left) };
}

test('a second tap in a hurry says nothing about the next foods', async () => {
  const { card, saved, redraw } = asked();
  const have = button(card.element, 'Vybrané máme');
  const first = have.tap();
  await have.tap();
  await first;
  // The answer is saved, but the list was not drawn yet.
  await have.tap();
  redraw();
  await have.tap();
  await button(card.element, 'Už se neptat').tap();
  assert.deepEqual(saved, [{ names: FOODS.slice(0, 12), asked: FOODS.slice(0, 12) }]);
  assert.equal(card.element.hidden, true);
});

test('the next foods come with the next visit', async () => {
  const { card, saved } = asked();
  await button(card.element, 'Vybrané máme').tap();
  const next = staplesCard(async () => {});
  next.draw(FOODS.slice(12));
  assert.equal(next.element.hidden, false);
  await button(next.element, 'Vybrané máme').tap();
  assert.deepEqual(saved[1].names, FOODS.slice(12, 24));
});

test('an answer that was not saved can be given again', async () => {
  const { card, saved, redraw } = asked({ status: 500 });
  const have = button(card.element, 'Vybrané máme');
  await button(card.element, FOODS[0]).tap();
  await assert.rejects(have.tap());
  redraw();
  assert.equal(card.element.hidden, false);
  await assert.rejects(have.tap());
  assert.deepEqual(saved.map(({ names }) => names), [FOODS.slice(1, 12), FOODS.slice(1, 12)]);
});
