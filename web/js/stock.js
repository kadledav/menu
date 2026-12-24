// The order of what is at home.

/** What is to be used up goes first, otherwise the order stays. */
export const markedFirst = (foods) => [...foods.filter((food) => food.use_up), ...foods.filter((food) => !food.use_up)];

/** The foods in the order of those `shown` now; new ones at the end. */
export function inOrderOf(shown, foods) {
  const place = new Map(shown.map(({ id }, index) => [id, index]));
  const at = ({ id }) => place.get(id) ?? shown.length;
  return [...foods].sort((a, b) => at(a) - at(b));
}
