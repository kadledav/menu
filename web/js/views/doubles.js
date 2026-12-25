// A dish that is in one week more than once: whoever planned it may not have meant that.

import { listed, weekday } from '../format.js';

const TIMES = { 2: 'Dvakrát', 3: 'Třikrát' };

/** Says so of each of these dishes, with their `name` and `days`. */
export const sayDoubles = (doubles) => doubles.map(({ name, days }) =>
  `${TIMES[days.length] ?? `${days.length}krát`} v něm teď je: ${name} (${listed(days.map(weekday))}).`);

/**
 * Those of the days of a week, when at least one of theirs `isNew`. Food cooked before is
 * there twice on purpose.
 */
export function doublesOf(week, isNew) {
  const dishes = new Map();
  for (const { date, meal, cooked_on: cookedOn } of week) {
    if (!meal || cookedOn) continue;
    const dish = dishes.get(meal.id) ?? { name: meal.name, days: [] };
    dishes.set(meal.id, dish);
    dish.days.push(date);
  }
  return [...dishes.values()].filter(({ days }) => days.length > 1 && days.some(isNew));
}
