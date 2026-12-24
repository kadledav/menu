// The way back from a wrong tap, where the thumb is.

import { h } from '../dom.js';

const SHOWN_MS = 6000;
/** It may appear right under a finger that is about to tap something else. */
const NEW_MS = 500;

let left = null;
/** What was `done` here can be taken back on the screen that is shown next. */
export const leaveUndo = (done) => { left = done; };
/** What the screen before this one left, once. */
export function takeLeftUndo() {
  const done = left;
  left = null;
  return done;
}

export function undoBar(undo) {
  let timer = 0;
  let since = 0;
  let what = null;
  let onGone = null;
  const text = h('span', {});
  /** Nobody can take it back any more. */
  const settle = () => {
    const settled = onGone;
    onGone = null;
    settled?.();
  };
  const hide = () => {
    clearTimeout(timer);
    element.hidden = true;
    what = null;
    settle();
  };
  const back = () => {
    if (performance.now() - since < NEW_MS) return;
    const taken = what;
    onGone = null;
    hide();
    if (taken) undo(taken);
  };
  const element = h('div', { class: 'undo', hidden: true },
    text, h('button', { type: 'button', onclick: back }, 'Vrátit'));
  return {
    element,
    hide,
    /** `gone` is called once it cannot be taken back any more. */
    show: (message, taken, gone = null) => {
      settle();
      onGone = gone;
      if (element.hidden) since = performance.now();
      text.textContent = message;
      what = taken;
      element.hidden = false;
      clearTimeout(timer);
      timer = setTimeout(hide, SHOWN_MS);
    },
  };
}
