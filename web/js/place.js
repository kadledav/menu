// Where somebody was on a screen they left for a recipe: how far they had scrolled
// and what they had typed into its search. Whoever comes back goes on from there.
// Whoever left it for something else starts anew.

/** After that nobody remembers what they were looking for. */
const KEPT_MS = 30 * 60_000;
/** Recipes, their forms and cooking open over another screen. */
const isOver = (address) => /^(?:jidla\/|varit\/)/.test(address);

let kept = new Map();
let typed = new Map();

/** The screen `from` gives way to the screen `to`; `y` is how far it is scrolled. */
export function leave(from, to, y, now = Date.now()) {
  if (from === to) return;
  if (isOver(to)) kept.set(from, { y, words: typed.get(from) ?? '', since: now });
  else kept.delete(from);
  typed.delete(from);
}

/** What is typed into the search of the screen now. */
export function keepWords(address, words) {
  typed.set(address, words);
}

const NOWHERE = { y: 0, words: '' };

/** How the screen was left, or its top with nothing typed. */
export function placeOf(address, now = Date.now()) {
  const place = kept.get(address);
  return place && now - place.since < KEPT_MS ? place : NOWHERE;
}

export function forgetPlaces() {
  kept = new Map();
  typed = new Map();
}
