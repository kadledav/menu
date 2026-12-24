// "Na zítra vyndat z mrazáku": meat and fish for the dinner of tomorrow. The line is there
// until somebody takes it out, on either phone.

import { h, notice, redraw } from '../dom.js';
import { listed, tied } from '../format.js';
import { answer, sayItWaits } from './answer.js';

/** The line, hidden while there is nothing to take out; `ways` keeps the ways back of the screen. */
export function freezerLine(ways) {
  const element = h('div', { class: 'question beside', hidden: true });
  // What the server says is to be taken out.
  let shown = null;

  const send = async ({ date, meal_id, foods }, out) => {
    const { isWaiting, refused } = await answer([{
      kind: 'freezer', date, meal_id, keys: foods.map(({ key }) => key), out,
    }]);
    if (refused) notice(refused);
    else if (isWaiting) sayItWaits();
  };
  const names = ({ foods }) => h('b', {}, tied(listed(foods.map(({ name }) => name))));
  const ask = (now) => {
    shown = now;
    redraw(element,
      h('p', {}, 'Na\u00a0zítra vyndat z\u00a0mrazáku: ', names(now)),
      h('button', { class: 'chip small', onclick: () => sayOut(now) }, 'Vyndáno'));
  };
  const sayOut = async (now) => {
    shown = null;
    const back = ways.add(h('button', {
      class: 'chip small', 'aria-label': 'Vrátit do mrazáku',
      onclick: async () => {
        ways.drop(back);
        ask(now);
        await send(now, false);
      },
    }, 'Vrátit'));
    redraw(element, h('p', { role: 'status' }, 'Vyndáno: ', names(now)), back);
    await send(now, true);
  };

  return {
    element,
    /** Null when there is nothing to take out. The way back stays as long as that is so. */
    draw(now) {
      if (JSON.stringify(now) === JSON.stringify(shown)) return;
      element.hidden = !now;
      if (now) ask(now);
      else shown = null;
    },
  };
}
