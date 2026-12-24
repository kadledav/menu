// At most one question on the first screen, to be answered with one tap or not
// at all.

import { put } from '../api.js';
import { h, notice, redraw } from '../dom.js';
import { listed, tied } from '../format.js';
import { shop } from '../shop.js';

/** What the couple says about a dinner. */
const TASTES = [['often', 'Dáme si častěji'], ['sometimes', 'Občas'], ['never', 'Už ne']];

const SAID = {
  often: 'Bude se nabízet častěji.', sometimes: 'Bude se nabízet občas.', never: 'Už se nebude nabízet.',
};

/** What became of food that was left. Meat is asked about piece by piece, the rest at once. */
const LEFT = [['soon', 'Brzy uvaříme'], ['frozen', 'Dali jsme do mrazáku'], ['gone', 'Už nemáme']];

/**
 * `changed` is called when food is to be used up, which changes what is offered, and with
 * true when a dinner may lack what is gone; `ways` keeps the ways back of the screen.
 */
export function questionLine(question, changed, ways) {
  const box = h('div', { class: 'question' });
  const chip = (label, onclick, attrs) => h('button', { class: 'chip', onclick, ...attrs }, label);

  const say = async (taste) => {
    const { before } = await put(`/meals/${question.meal_id}/taste`, { taste });
    // It stays there until the screen is left: buttons above must not move.
    const back = ways.add(chip('Vrátit', async () => {
      await put(`/meals/${question.meal_id}/taste`, { taste: before });
      ways.drop(back);
      draw();
    }, { class: 'chip small', 'aria-label': 'Vrátit odpověď' }));
    redraw(box, h('p', { role: 'status' }, SAID[taste]), h('div', {}, back));
  };
  // Goes with the changes of the shopping, so it is not lost without a connection.
  const answer = async (said) => {
    asked[0].forEach(({ key }) => shop.change({ kind: 'left', key, answer: said, stamp: question.stamp }));
    asked = asked.slice(1);
    isSoon ||= said === 'soon';
    isGone ||= said === 'gone';
    draw();
    await shop.sync();
    const isWaiting = shop.isWaiting();
    const [refused] = shop.takeRefused();
    // Where another question follows, nothing covers it or moves it.
    const isLacking = isGone && !asked.length;
    if (!isWaiting && (said === 'soon' || isLacking)) await changed(isLacking);
    if (refused) notice(refused);
    else if (asked.length) return;
    else if (isWaiting) notice('Odpověď je v\u00a0telefonu a\u00a0odešle se, až bude spojení.');
    else if (isSoon) notice('Přednostně nabídneme jídla, kde se to využije.');
  };

  let isGone = false;
  let isSoon = false;
  let asked = question.foods ?? [];
  const drawLeft = () => {
    box.hidden = !asked.length;
    if (!asked.length) return;
    redraw(box,
      h('p', {}, 'Zbylo z\u00a0nákupu: ', h('b', {}, tied(listed(asked[0].map(({ name }) => name))))),
      h('div', {}, LEFT.map(([said, label]) => chip(label, () => answer(said)))));
  };
  const draw = () => (question.kind === 'left'
    ? drawLeft()
    : redraw(box,
      h('p', {}, 'Včera: ', h('b', {}, tied(question.name)), '. Jaké to bylo?'),
      h('div', {}, TASTES.map(([taste, label]) => chip(label, () => say(taste))))));
  draw();
  return box;
}
