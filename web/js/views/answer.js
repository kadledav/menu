// Answers of the first screen go with the changes of the shopping, so they are not lost
// without a connection.

import { notice } from '../dom.js';
import { shop } from '../shop.js';

/**
 * Sends these changes, now or once it is possible. Tells whether they wait in the phone,
 * and what the server refused.
 */
export async function answer(changes) {
  changes.forEach((change) => shop.change(change));
  await shop.sync();
  const [refused] = shop.takeRefused();
  return { isWaiting: shop.isWaiting(), refused };
}

export const sayItWaits = () => notice('Odpověď je v\u00a0telefonu a\u00a0odešle se, až bude spojení.');

/** Is anything in the phone that the server does not have? */
export const isAnyWaiting = () => shop.isWaiting();
