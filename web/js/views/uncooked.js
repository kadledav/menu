// "Nakonec jsme nevařili": a dinner of a past day was planned and not cooked. Its food
// is at home still, and one tap puts it to another evening.

import { get, post } from '../api.js';
import { h, notice, redraw, sheet } from '../dom.js';
import { capital, dayMonth, mondayOf, onDay, tied, weekday } from '../format.js';
import { waysBack } from '../ways.js';
import { answer, isAnyWaiting, sayItWaits } from './answer.js';
import { madeWay, whereTo, withOthers } from './move.js';

/** "Dát na pátek", without the date: the evening is of this week. */
const toDay = (date) => `Dát ${onDay(date).replace(/ \d.*$/, '')}`;

/** A date at the end has its dot already. */
const sentence = (text) => text.replace(/\.?$/, '.');

/** What is sent to have it on another evening. Tonight it comes over whatever is planned. */
const onto = (date, { tonight }, today) => ({ kind: 'uncooked', to: date, ...(date === today && { over: tonight.revision }) });

/** Food for a second evening was cooked before: then it is only not eaten. */
export const notCooked = ({ is_cooked: isCooked }) => (isCooked ? 'Nakonec jsme to nejedli' : 'Nakonec jsme nevařili');

/**
 * The way back leaves alone an evening that somebody changed since the dinner went to it.
 * Whoever took it back expects something else to be there, so that is said.
 */
const sayIfStays = async (date, meal) => {
  const days = await get(`/week/${mondayOf(date)}`);
  if (!days.some((day) => day.date === date && day.meal?.id === meal)) return;
  notice(`${capital(onDay(date))} zůstává, co je v\u00a0plánu: mezitím to někdo změnil.`);
};

/**
 * Draws into `box` what somebody says about the dinner of `asked`, which was not cooked:
 * another evening for it, or none, and the way back. `today` is the day of the server.
 * `changed` is called after every change the server has; `again` draws the question once
 * it is taken back. `states` gets what is said, before anything is sent: whether there is
 * something to decide yet, `isDeciding`, whether the answer waits in the phone,
 * `isWaiting`, and `isTrue`, see `follow`.
 */
function answers(box, asked, { today, ways, changed, again, states = () => {} }) {
  const { date, meal_id, name, again: second, is_cooked: isCooked } = asked;
  // As the server last told it.
  let evening = asked;
  const what = isCooked ? 'zůstalo uvařené.'
    : `nevařilo se, suroviny zůstávají doma.${second ? ' Druhý večer z\u00a0plánu zmizel.' : ''}`;
  // What is on the screen: `state`, its words and its way back.
  let state = {};
  let words = null;
  let way = null;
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
    await settle({ isWaiting, refused });
    if (!isWaiting && isDecided) await changed();
  };
  const back = () => {
    const button = ways.add(h('button', {
      class: 'chip small', 'aria-label': 'Vrátit odpověď',
      onclick: async () => {
        const { day } = state;
        ways.drop(button);
        again();
        const settle = async ({ isWaiting, refused }) => {
          if (refused) shown();
          else if (day && !isWaiting) await sayIfStays(day, meal_id);
        };
        await send({ kind: 'cooked' }, { settle });
      },
    }, 'Vrátit'));
    return button;
  };
  /** `button` is the way back that is there already, when nobody did anything new. */
  const say = (text, { buttons = [], button, ...now } = {}) => {
    shown = (kept) => {
      state = now;
      words = text;
      way = kept ?? back();
      states({ ...now, isTrue: follow });
      redraw(box, h('p', { role: 'status' }, h('b', {}, tied(name)), text), h('div', {}, buttons, way));
    };
    shown(button);
  };

  const nowhere = (button) => say(': nepočítá se jako snědené.', { button });
  /** Where it is, and where the dinner went that `made` way for it. */
  const whereIs = (day, made = []) => {
    const others = made.filter((dinner) => dinner.meal_id !== meal_id);
    const seconds = others.filter(({ again: isSecond }) => isSecond);
    const firsts = others.filter(({ again: isSecond }) => !isSecond)
      .map((dinner) => withOthers(whereTo(dinner, dinner.to, dinner.people), seconds.filter((second) => second.meal_id === dinner.meal_id)));
    return [`: naplánováno ${on(day)}`, ...firsts].map(sentence).join(' ');
  };
  const on = (day) => (day === today ? 'na dnešek' : onDay(day));
  const putTo = (day, made, button) => say(whereIs(day, made), { day, button });
  const leave = async () => {
    nowhere();
    const { isWaiting } = await answer([]);
    if (!isWaiting) await changed();
  };
  const putOff = async (day) => {
    putTo(day);
    // The other phone may have been faster, or will be.
    const settle = async ({ isWaiting, refused }) => {
      if (refused) nowhere();
      else if (isWaiting) say(`: naplánuje se ${on(day)}, až bude spojení.`, { isWaiting });
      // Only the server knows what made way.
      else if (day === today) await follow();
    };
    await send(onto(day, evening, today), { settle });
  };
  const draw = (button) => {
    const { later, moved, tonight, free } = evening;
    if (later) putTo(later, moved, button);
    else if (tonight || free) {
      say(`: ${what}`, {
        button,
        isDeciding: true,
        buttons: [
          tonight && h('button', { class: 'chip', onclick: () => putOff(today) }, 'Dáme si to dnes'),
          free && free !== today && h('button', { class: 'chip', onclick: () => putOff(free) }, toDay(free)),
          h('button', { class: 'chip leave', onclick: leave }, 'Nechat být'),
        ],
      });
    } else nowhere(button);
  };
  /**
   * Is it still so? The words follow what the other phone did or what was sent only now,
   * but an evening that the dinner is not on any more is not spoken of.
   */
  const follow = async () => {
    if (isAnyWaiting()) return true;
    const now = await get(`/evening/${date}`);
    if (!now?.is_uncooked || (state.day && now.later !== state.day)) return false;
    const { free, tonight } = evening;
    evening = now;
    if (now.later) {
      if (words !== whereIs(now.later, now.moved)) putTo(now.later, now.moved, way);
    } else if (state.isWaiting) nowhere(way);
    else if (state.isDeciding && (now.free !== free || now.tonight?.revision !== tonight?.revision)) draw(way);
    return true;
  };
  return { draw, send };
}

/** Says that the dinner of `evening` was not cooked and draws what follows, see `answers`. */
export async function sayUncooked(box, evening, how) {
  const { draw, send } = answers(box, evening, how);
  draw();
  await send({ kind: 'uncooked' }, { isDecided: !evening.free && !evening.tonight });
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

/**
 * The rest of the dinner of `evening` is eaten tonight, over whatever `day`, the one of
 * today, has. Answers what happened, as the changes in move.js.
 */
export async function haveRest({ date, meal_id }, day) {
  const on = { date: day.date, revision: day.revision };
  return madeWay(day, await post('/today/rest', { cooked: date, meal_id, on }));
}

/** The dinner of `evening` was not cooked, or not eaten, and comes tonight; null when it cannot now. */
async function haveUncooked(evening, day) {
  const dinner = { date: evening.date, meal_id: evening.meal_id };
  const { isWaiting, refused } = await answer([{ ...dinner, ...onto(day.date, evening, day.date) }]);
  if (refused) notice(refused);
  else if (isWaiting) sayItWaits();
  if (refused || isWaiting) return null;
  const now = () => get(`/evening/${evening.date}`);
  const { moved } = await now();
  const undo = async () => {
    const back = await answer([{ ...dinner, kind: 'cooked' }]);
    if (back.refused) notice(back.refused);
    else if (!back.isWaiting) await sayIfStays(day.date, evening.meal_id);
  };
  const isTrue = async () => {
    const { later, moved: movedNow } = await now() ?? {};
    return later === day.date && JSON.stringify(movedNow) === JSON.stringify(moved);
  };
  return { ...madeWay(day, { moved, undo: [] }), undo, isTrue };
}

/** Asks what became of the dinner of yesterday, and has it tonight. Resolves as `haveRest`, or with null. */
export async function openYesterday(evening, day) {
  let done = null;
  await sheet('Včerejší večeře', (close) => {
    const choice = (have, title, says) => h('button', {
      type: 'button',
      onclick: async () => {
        done = await have(evening, day);
        close();
      },
    }, h('span', { class: 'two-rows' }, title, h('small', {}, says)));
    return h('div', { class: 'move-sheet' },
      h('p', {}, h('b', {}, tied(evening.name)), '. Dáte si to dnes?'),
      evening.tonight.has_rest && choice(haveRest, 'Zbylo nám', 'stačí ohřát'),
      evening.is_cooked ? choice(haveUncooked, 'Nejedli jsme to', 'je to uvařené, stačí ohřát')
        : choice(haveUncooked, 'Nevařili jsme', 'uvaříme to dnes'));
  });
  return done;
}
