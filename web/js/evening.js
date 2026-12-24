// The dinner of today as this phone last saw it, with its recipe, for a kitchen
// without a connection.

const KEY = 'menu-evening';
/** Changes with the shape of what is stored; another one is thrown away. */
const VERSION = 1;

function read() {
  try {
    const kept = JSON.parse(localStorage.getItem(KEY));
    return kept?.version === VERSION && kept.recipe ? kept : null;
  } catch {
    return null;
  }
}

/** `recipe` is of the dinner planned for `who` on that day; `cooked` when that was done before. */
export function keepEvening({ date, who, recipe, cooked = false }) {
  try {
    localStorage.setItem(KEY, JSON.stringify({ version: VERSION, date, who, recipe, cooked }));
  } catch {
    // Rather none than an old one.
    dropEvening();
  }
}

/** Nothing is planned, or somebody logged out. */
export function dropEvening() {
  try {
    localStorage.removeItem(KEY);
  } catch { /* nothing was stored */ }
}

/** The last known dinner of that day, or null. */
export function knownEvening(date) {
  const kept = read();
  return kept?.date === date ? kept : null;
}

/** The recipe of the last known dinner, when it is this meal for the same people and day. */
export function knownRecipe(meal, who, date) {
  const kept = date && knownEvening(date);
  return kept && kept.who === who && String(kept.recipe.id) === String(meal) ? kept.recipe : null;
}
