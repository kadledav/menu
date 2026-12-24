// What recipes count by pieces and shops sell together: garlic by heads, spring onions by
// bunches. Only for the eye; the list goes on counting in what the recipes say.

import { plural } from './format.js';

const BUNCH = ['svazek', 'svazky', 'svazků'];
/** The name, the whole amount, how many are sold together and what that is called. */
const TOGETHER = [
  // Nothing else has cloves. A few grams of it next to them make no other head.
  [/./, /^(?:\d g \+ )?(\d+) strouž(?:ky|ků)$/, 10, ['palice', 'palice', 'palic']],
  [/^((jarní|lahůdkov\S+) cibul|cibul\S* (jarní|lahůdkov))/i, /^(\d+)×$/, 6, BUNCH],
  [/^ředkvič/i, /^(\d+)×$/, 10, BUNCH],
];

/**
 * The amount to buy as it is shown: "15 stroužků (2 palice)". A few pieces, less than a half
 * of what is sold together, are mostly at home and stay as they are.
 */
export function toBuy({ name, quantity }) {
  for (const [names, amounts, together, words] of TOGETHER) {
    const count = Number(names.test(name) && quantity?.match(amounts)?.[1]);
    if (count * 2 >= together) {
      const bunches = plural(Math.ceil(count / together), ...words);
      return `${quantity} (${bunches.replace(' ', '\u00a0')})`;
    }
  }
  return quantity;
}
