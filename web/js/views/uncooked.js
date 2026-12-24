// "Nakonec jsme nevařili": a dinner of a past day was planned and not cooked. Its food
// is at home still, and one tap puts it to another evening.

import { get } from '../api.js';
import { h, notice, redraw, sheet } from '../dom.js';
import { dayMonth, onDay, tied, weekday } from '../format.js';
import { waysBack } from '../ways.js';
import { answer, sayItWaits } from './answer.js';

/** What was said of a dinner of a past day: is there still something to decide? */
export const DECIDING = 'deciding';

/** "Dát na pátek", without the date: the evening is of this week. */
const toDay = (date, today) => (date === today ? 'Dát na dnešek' : `Dát ${onDay(date).replace(/ \d.*$/, '')}`);

/** Food for a second evening was cooked before: then it is only not eaten. */
export const notCooked = ({ is_cooked: isCooked }) => (isCooked ? 'Nakonec jsme to nejedli' : 'Nakonec jsme nevařili');

/**
 * Draws into `box` what somebody says about the dinner of `evening`, which was not cooked:
 * another evening for it, or none, and the way back. `today` is the day of the server.
 * `changed` is called after every change the server has; `again` draws the question once
 * it is taken back. `states` gets what the words are true for, before anything is sent:
 * DECIDING, the day it is to be had on, or null when that depends on nothing.
 */
function answers(box, evening, { today, ways, changed, again, states = () => {} }) {
  const { date, meal_id, name, free, later, again: second, is_cooked: isCooked } = evening;
  const what = isCooked ? 'zůstalo uvařené.'
    : `nevařilo se, suroviny zůstávají doma.${second ? ' Druhý večer z\u00a0plánu zmizel.' : ''}`;
  let shown = () => {};
  /**
   * `settle` draws what holds after the answer of the server. Only then the screen looks at
   * the plan again, and nobody is asked about the food while the dinner may still get
   * another evening.
   */
  const send = async (change, { settle = () => {}, isDecided = true } = {}) => {
    const { isWaiting, refused } = await answer([{ date, meal_id, ...change }]);
    if (refused) notice(refused);
    else if (isWaiting) sayItWaits();
    settle({ isWaiting, refused });
    if (!isWaiting && isDecided) await changed();
  };
  const back = () => {
    const button = ways.add(h('button', {
      class: 'chip small', 'aria-label': 'Vrátit odpověď',
      onclick: async () => {
        ways.drop(button);
        again();
        await send({ kind: 'cooked' }, { settle: ({ refused }) => refused && shown() });
      },
    }, 'Vrátit'));
    return button;
  };
  const say = (state, text, ...buttons) => {
    shown = () => {
      states(state);
      redraw(box, h('p', { role: 'status' }, h('b', {}, tied(name)), text), h('div', {}, buttons, back()));
    };
    shown();
  };

  const nowhere = () => say(null, ': nepočítá se jako snědené.');
  const putTo = (day) => say(day, `: naplánováno ${onDay(day)}`);
  const leave = async () => {
    nowhere();
    const { isWaiting } = await answer([]);
    if (!isWaiting) await changed();
  };
  const putOff = async () => {
    putTo(free);
    // The other phone may have been faster, or will be.
    const settle = ({ isWaiting, refused }) => {
      if (refused) nowhere();
      else if (isWaiting) say(free, `: naplánuje se ${onDay(free)}, až bude spojení.`);
    };
    await send({ kind: 'uncooked', to: free }, { settle });
  };
  const draw = () => {
    if (later) putTo(later);
    else if (free) {
      say(DECIDING, `: ${what}`,
        h('button', { class: 'chip', onclick: putOff }, toDay(free, today)),
        h('button', { class: 'chip leave', onclick: leave }, 'Nechat být'));
    } else nowhere();
  };
  return { draw, send };
}

/** Says that the dinner of `evening` was not cooked and draws what follows, see `answers`. */
export async function sayUncooked(box, evening, how) {
  const { draw, send } = answers(box, evening, how);
  draw();
  await send({ kind: 'uncooked' }, { isDecided: !evening.free });
}

/**
 * The same for any of the last days, from the week, also when it was said before.
 * Resolves once it is closed.
 */
export async function openUncooked(date, today) {
  const evening = await get(`/evening/${date}`);
  if (!evening) return;
  await sheet(`${weekday(date)} ${dayMonth(date)}`, () => {
    const box = h('div', { class: 'question' });
    const ways = waysBack(box);
    const again = () => redraw(box,
      h('p', {}, 'V\u00a0plánu bylo: ', h('b', {}, tied(evening.name))),
      h('div', {}, h('button', {
        type: 'button', class: 'chip', onclick: () => sayUncooked(box, evening, how),
      }, notCooked(evening))));
    const how = { today, ways, changed: async () => {}, again };
    if (evening.is_uncooked) answers(box, evening, how).draw();
    else again();
    return box;
  });
}
