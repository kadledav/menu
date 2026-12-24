// Amounts next to the steps of a recipe: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { amountsOf } from '../../web/js/amounts.js';
import { stepsOf } from '../../web/js/steps.js';

const scaled = [{ quantity: '40 g', name: 'hladká mouka' }, { quantity: '2×', name: 'cibule' }, { quantity: '1×', name: 'kuře' }];
const FLOUR = { line: 0, name: 'hladká mouka' };
const ONION = { line: 1, name: 'cibule' };
const CHICKEN = { line: 2, name: 'kuře' };
const shown = (steps, spoken) => amountsOf(steps, { scaled, spoken: spoken.map(([text, ...foods]) => ({ text, foods })) })
  .map((step) => step.map(({ name, amount }) => `${name} ${amount}`));

test('a step gets the amounts of its sentences', () => {
  const steps = stepsOf('1. Cibuli osmahněte.  Zaprašte\u00a0moukou.\n2. Vařte 10 minut.');
  assert.deepEqual(shown(steps, [['Cibuli osmahněte.', ONION], ['Zaprašte moukou.', FLOUR]]), [['cibule 2×', 'hladká mouka 40 g'], []]);
  // Once, although it is there twice.
  assert.deepEqual(shown(['Vsypte mouku. Mouku promíchejte.'], [['Vsypte mouku.', FLOUR], ['Mouku promíchejte.', FLOUR]]),
    [['hladká mouka 40 g']]);
});

test('a food the steps speak of more than once has a total', () => {
  const spoken = [['Vsypte mouku.', { ...FLOUR, is_total: true }, ONION], ['Obalte kuře moukou.', { ...FLOUR, is_total: true }, { ...CHICKEN, is_total: true }]];
  assert.deepEqual(shown(['Vsypte mouku.', 'Obalte kuře moukou.'], spoken),
    [['hladká mouka celkem 40 g', 'cibule 2×'], ['hladká mouka celkem 40 g', 'kuře celkem 1×']]);
});

test('a dish started before the update has none', () => {
  assert.deepEqual(amountsOf(['Vsypte mouku.'], { scaled }), [[]]);
});
