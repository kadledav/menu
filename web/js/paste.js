// What to say after a pasted recipe was taken apart.

import { plural } from './format.js';

const lines = (text) => text.split('\n').filter(Boolean).length;

/** Only of what was really put in the fields, `isFilled` by their names, is it said to be there. */
export function pasteStatus(read, isFilled) {
  const found = [
    isFilled.ingredients && plural(read.food_count, 'surovina', 'suroviny', 'surovin'),
    isFilled.steps && plural(lines(read.steps), 'krok', 'kroky', 'kroků'),
    isFilled.servings && plural(read.servings, 'porce', 'porce', 'porcí'),
  ].filter(Boolean);
  const isKept = (field) => read[field] && !isFilled[field];
  const kept = (isKept('ingredients') && isKept('steps') && 'Suroviny i\u00a0postup už byly vyplněné, ty zůstaly.')
    || (isKept('ingredients') && 'Suroviny už byly vyplněné, ty zůstaly.')
    || (isKept('steps') && 'Postup už byl vyplněný, ten zůstal.');
  if (!read.ingredients && !read.steps) return 'Suroviny ani postup v\u00a0tom textu nejsou.';
  return [
    found.length > 0 && `Rozdělené: ${found.join(', ')}.`,
    kept,
    read.is_first_only && 'Vzala se jen první část textu. Jestli k\u00a0jídlu patří i\u00a0ta další, třeba krém, dopište ji do Surovin a\u00a0Postupu.',
    found.length > 0 && 'Než to uložíte, projděte to níž.',
  ].filter(Boolean).join(' ');
}
