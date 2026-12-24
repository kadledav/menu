// What is said after a recipe was pasted: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { pasteStatus } from '../../web/js/paste.js';

const read = { food_count: 7, ingredients: '1 vejce\n…', steps: 'Vařte.\nJezte.', servings: 4, is_first_only: false };
const all = { ingredients: true, steps: true, servings: true };
const said = (recipe, isFilled) => pasteStatus({ ...read, ...recipe }, { ...all, ...isFilled }).replaceAll('\u00a0', ' ');

test('only what was filled in is counted', () => {
  assert.equal(said({}, {}), 'Rozdělené: 7 surovin, 2 kroky, 4 porce. Než to uložíte, projděte to níž.');
  assert.equal(said({}, { ingredients: false }),
    'Rozdělené: 2 kroky, 4 porce. Suroviny už byly vyplněné, ty zůstaly. Než to uložíte, projděte to níž.');
  assert.equal(said({}, { steps: false, servings: false }),
    'Rozdělené: 7 surovin. Postup už byl vyplněný, ten zůstal. Než to uložíte, projděte to níž.');
  assert.equal(said({}, { ingredients: false, steps: false, servings: false }), 'Suroviny i postup už byly vyplněné, ty zůstaly.');
});

test('a part that is not there, and more recipes in one text', () => {
  assert.equal(said({ steps: '' }, { steps: false, servings: false }), 'Rozdělené: 7 surovin. Než to uložíte, projděte to níž.');
  assert.equal(said({ ingredients: '', steps: '' }, {}), 'Suroviny ani postup v tom textu nejsou.');
  assert.match(said({ is_first_only: true }, {}), /Vzala se jen první část textu\. Jestli k jídlu patří i ta další, třeba krém, dopište ji do Surovin a Postupu\./);
});
