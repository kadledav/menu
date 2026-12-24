// Amounts as a shop sells them: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { toBuy } from '../../web/js/bunches.js';

const shown = (name, quantity) => toBuy({ name, quantity })?.replace('\u00a0', ' ') ?? null;

test('many cloves and spring onions are heads and bunches', () => {
  assert.equal(shown('česnek', '15 stroužků'), '15 stroužků (2 palice)');
  assert.equal(shown('česnek', '10 stroužků'), '10 stroužků (1 palice)');
  assert.equal(shown('česneku', '41 stroužků'), '41 stroužků (5 palic)');
  assert.equal(shown('jarní cibulky', '10×'), '10× (2 svazky)');
  assert.equal(shown('Jarní cibulka', '3×'), '3× (1 svazek)');
  assert.equal(shown('cibulka jarní', '8×'), '8× (2 svazky)');
  assert.equal(shown('česnek', '8 g + 10 stroužků'), '8 g + 10 stroužků (1 palice)');
  assert.equal(shown('ředkvičky', '12×'), '12× (2 svazky)');
});

test('everything else stays as it is', () => {
  for (const [name, quantity] of [
    ['česnek', '4 stroužky'], ['česnek', '1 stroužek'], ['česnek', '2×'], ['česnek', '15 stroužků + 2×'],
    ['česnek', '15 stroužků a víc'], ['jarní cibulky', '2×'], ['jarní cibulky', '1 svazek'], ['cibule', '10×'],
    ['cibulka', '10×'], ['jarní cibulky', '200 g'], ['jarní cibulky', '12× + 1 svazek'], ['česnek', '80 g + 10 stroužků'], ['mouka', '1 kg'],
  ]) assert.equal(shown(name, quantity), quantity);
  assert.equal(shown('česnek', null), null);
  assert.equal(toBuy({ name: 'sůl' }), undefined);
});
