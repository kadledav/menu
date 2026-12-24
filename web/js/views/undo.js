// The way back from a wrong tap, where the thumb is.

import { h } from '../dom.js';

const SHOWN_MS = 6000;
/** It may appear right under a finger that is about to tap something else. */
const NEW_MS = 500;

export function undoBar(undo) {
  let timer = 0;
  let since = 0;
  let what = null;
  const text = h('span', {});
  const hide = () => {
    clearTimeout(timer);
    element.hidden = true;
    what = null;
  };
  const back = () => {
    if (performance.now() - since < NEW_MS) return;
    const taken = what;
    hide();
    if (taken) undo(taken);
  };
  const element = h('div', { class: 'undo', hidden: true },
    text, h('button', { type: 'button', onclick: back }, 'Vrátit'));
  return {
    element,
    hide,
    show: (message, taken) => {
      if (element.hidden) since = performance.now();
      text.textContent = message;
      what = taken;
      element.hidden = false;
      clearTimeout(timer);
      timer = setTimeout(hide, SHOWN_MS);
    },
  };
}
