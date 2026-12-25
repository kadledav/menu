// At most one question on the first screen, to be answered with one tap or not
// at all.

import { put } from '../api.js';
import { h, notice, redraw } from '../dom.js';
import { listed, tied } from '../format.js';
import { answer, sayItWaits } from './answer.js';
import { notCooked, sayUncooked } from './uncooked.js';

/** What the couple says about a dinner. */
const TASTES = [['often', 'Dáme si častěji'], ['sometimes', 'Občas'], ['never', 'Už ne']];

const SAID = {
  often: 'bude se nabízet častěji.', sometimes: 'bude se nabízet občas.', never: 'už se nebude nabízet.',
};

/** What became of food that was left. Meat is asked about piece by piece, the rest at once. */
const LEFT = [['soon', 'Brzy uvaříme'], ['frozen', 'Dali jsme do mrazáku'], ['gone', 'Už nemáme']];

/**
 * `changed` is called when food is to be used up, which changes what is offered, and with
 * true when the dinners or what they lack may have changed; `ways` keeps the ways back of
 * the screen. `today` is the day of the server. `eatRest` is for what was left of the
 * dinner that is asked about.
 *
 * Answers its `element`; whether nobody touched the question, `isAsked`, somebody still has
 * something to decide, `isDeciding`, or the answer is about the plan, `isOfPlan`, or waits
 * in the phone, `isWaiting`; and `isTrue`, whether the plan is what the answer says. Its
 * words follow what changed only a little.
 */
export function questionLine(question, changed, ways, today, eatRest) {
  const box = h('div', { class: 'question' });
  let isAsked = true;
  // The answer about the plan on the screen, see `answers` of a dinner not cooked.
  let plan = null;
  const chip = (label, onclick, attrs) => h('button', { class: 'chip', onclick, ...attrs }, label);

  const say = async (taste) => {
    const { before } = await put(`/meals/${question.meal_id}/taste`, { taste });
    isAsked = false;
    // It stays there until the screen is left: buttons above must not move.
    const back = ways.add(chip('Vrátit', async () => {
      await put(`/meals/${question.meal_id}/taste`, { taste: before });
      ways.drop(back);
      draw();
    }, { class: 'chip small', 'aria-label': 'Vrátit odpověď' }));
    redraw(box, h('p', { role: 'status' }, h('b', {}, tied(question.name)), `: ${SAID[taste]}`), h('div', {}, back));
  };
  const tellLeft = async (said) => {
    const changes = asked[0].map(({ key }) => ({ kind: 'left', key, answer: said, stamp: question.stamp }));
    asked = asked.slice(1);
    isSoon ||= said === 'soon';
    isGone ||= said === 'gone';
    draw();
    const { isWaiting, refused } = await answer(changes);
    // Where another question follows, nothing covers it or moves it.
    const isLacking = isGone && !asked.length;
    if (!isWaiting && (said === 'soon' || isLacking)) await changed(isLacking);
    if (refused) notice(refused);
    else if (asked.length) return;
    else if (isWaiting) sayItWaits();
    else if (isSoon) notice('Přednostně nabídneme jídla, kde se to využije.');
  };
  const sayNotCooked = () => sayUncooked(box, question, {
    today, ways, changed: () => changed(true), again: () => draw(), states: (now) => {
      isAsked = false;
      plan = now;
    },
  });

  let isGone = false;
  let isSoon = false;
  let asked = question.foods ?? [];
  const drawLeft = () => {
    box.hidden = !asked.length;
    if (!asked.length) return;
    redraw(box,
      h('p', {}, 'Zbylo z\u00a0nákupu: ', h('b', {}, tied(listed(asked[0].map(({ name }) => name))))),
      h('div', {}, LEFT.map(([said, label]) => chip(label, () => tellLeft(said)))));
  };
  const draw = () => {
    plan = null;
    isAsked = true;
    if (question.kind === 'left') drawLeft();
    else {
      redraw(box,
        h('p', {}, 'Včera: ', h('b', {}, tied(question.name)), '. Jaké to bylo?'),
        h('div', {}, TASTES.map(([taste, label]) => chip(label, () => say(taste)))),
        h('div', { class: 'more' },
          question.tonight?.has_rest && chip('Zbylo, dáme si to dnes', eatRest),
          chip(notCooked(question), sayNotCooked)));
    }
  };
  draw();
  return {
    element: box,
    isAsked: () => isAsked,
    isDeciding: () => Boolean(plan?.isDeciding),
    isWaiting: () => Boolean(plan?.isWaiting),
    isOfPlan: () => plan !== null,
    isTrue: async () => !plan || plan.isTrue(),
  };
}
