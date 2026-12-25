// "Bez masa": an evening when somebody at the table eats no meat. It is said with the people
// of the evening and stays with it, whatever is planned.

import { get } from '../api.js';
import { notice } from '../dom.js';
import { fewNames, mondayOf, weekday } from '../format.js';
import { answer, isAnyWaiting, sayItWaits } from './answer.js';

const isSaid = async (date) => (await get(`/week/${mondayOf(date)}`)).some((day) => day.date === date && day.is_meatless);

/**
 * Says whether dinner on `date` is to be without meat. Answers what happened, as the changes
 * in move.js, with `isWaiting` while only this phone knows it, or null when it was refused.
 */
export async function sayMeatless(date, isOn, today) {
  const say = (is) => answer([{ kind: 'meatless', date, is_on: is }]);
  const { isWaiting, refused } = await say(isOn);
  if (refused) {
    notice(refused);
    return null;
  }
  if (isWaiting) sayItWaits();
  const what = isOn ? 'bez masa' : 'může být i\u00a0maso';
  return {
    says: date === today ? `Dnešek: ${what}` : `${weekday(date)}: ${what}`,
    undo: async () => {
      const back = await say(!isOn);
      if (back.refused) notice(back.refused);
      else if (back.isWaiting) sayItWaits();
    },
    isTrue: async () => isAnyWaiting() || await isSaid(date) === isOn,
    isWaiting,
  };
}

/**
 * What to say of the dinner of `day` that is not without meat though it was to be, or null.
 * `when` names the evening where that is not clear, `unsure` the foods that nobody is sure of.
 */
export function clashOf({ clash }, { when, unsure = [] } = {}) {
  if (!clash) return null;
  const wish = `${when ? `${when} má` : 'Má'} být bez masa`;
  return clash === 'yes' ? `${wish}, ale tohle jídlo maso má.` : `${wish}, ale u\u00a0tohohle jídla to není jisté${unsure.length ? `: ${fewNames(unsure)}` : ''}.`;
}

/** The same of a recipe, or null: whoever knows better can put it right there. */
export const unsureOf = ({ unsure_foods: unsure }) => (unsure?.length ? `Jestli je bez masa, není jisté: ${fewNames(unsure)}` : null);
