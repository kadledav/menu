// The only way the app creates DOM: text always ends up in text nodes, so
// nothing typed by a person can become markup.

/**
 * One action per tap: a listener that is still running ignores further clicks
 * and submits, and so does the second click of a double click, which would
 * otherwise land on whatever the first one has just drawn there.
 */
function once(listener) {
  if (switches.has(listener)) return listener;
  let running = false;
  return async (event) => {
    if (event.type === 'submit') event.preventDefault();
    if (running || (event.type === 'click' && event.detail > 1)) return;
    running = true;
    try {
      await listener(event);
    } finally {
      running = false;
    }
  };
}

const switches = new WeakSet();

/**
 * Marks a click listener for which every tap counts, however quick or while an
 * earlier one is still being saved: two taps on a switch turn it back.
 */
export function everyTap(listener) {
  switches.add(listener);
  return listener;
}

/**
 * An element. `on…` attributes take listeners, `true` sets a bare attribute,
 * `false`, null and undefined leave it out. Empty children are skipped.
 */
export function h(tag, attrs = {}, ...children) {
  return build(document.createElement(tag), attrs, children);
}

function build(element, attrs, children) {
  for (const [name, value] of Object.entries(attrs)) {
    if (typeof value === 'function') {
      const type = name.slice(2).toLowerCase();
      element.addEventListener(type, type === 'click' || type === 'submit' ? once(value) : value);
    }
    else if (value === true) element.setAttribute(name, '');
    else if (value !== false && value != null) element.setAttribute(name, String(value));
  }
  for (const child of children.flat(2)) {
    if (child != null && child !== false) element.append(child);
  }
  return element;
}

/**
 * Replaces the content of `parent`. When the keyboard focus was inside, it moves
 * to the control with the same `data-focus`, or else to the one marked
 * `data-autofocus`, or else to the first one.
 */
export function redraw(parent, ...children) {
  const active = document.activeElement;
  const held = parent.contains(active);
  const key = active?.dataset?.focus;
  parent.replaceChildren(...children.flat().filter(Boolean));
  if (!held) return;
  const same = key && parent.querySelector(`[data-focus="${CSS.escape(key)}"]`);
  (same || parent.querySelector('[data-autofocus]') || parent.querySelector('button, a, input, select'))?.focus();
}

/**
 * Rows of a list that is drawn again and again: `draw(list, items)` keeps the
 * element of every item that did not change, and with it the focus, the scroll
 * position and a tap that is just happening. `keyOf` tells the items apart.
 * Returns the items as their rows know them.
 */
export function keptRows(keyOf, row) {
  let kept = new Map();
  return (list, items) => {
    const active = document.activeElement;
    const focus = list.contains(active) ? active.dataset.focus : undefined;
    const next = new Map(items.map((item) => {
      const old = kept.get(keyOf(item));
      const same = old && JSON.stringify(old.item) === JSON.stringify(item);
      return [keyOf(item), same ? old : { item, element: row(item) }];
    }));
    kept = next;
    const wanted = [...next.values()].map(({ element }) => element);
    for (const element of [...list.children]) if (!wanted.includes(element)) element.remove();
    wanted.forEach((element, index) => {
      if (list.children[index] !== element) list.insertBefore(element, list.children[index] ?? null);
    });
    if (focus && !list.contains(document.activeElement)) {
      list.querySelector(`[data-focus="${CSS.escape(focus)}"]`)?.focus({ preventScroll: true });
    }
    return [...next.values()].map(({ item }) => item);
  };
}

// The dots of a line that does not fit would hang at an end of a row, so its
// parts then go one below the other, without them.
const fitted = new ResizeObserver((entries) => requestAnimationFrame(() => {
  for (const { target } of entries) {
    target.classList.remove('stacked');
    target.classList.toggle('stacked', target.lastElementChild?.offsetTop > target.firstElementChild?.offsetTop);
  }
}));

/** "30 min · pro dva", without the empty parts. */
export function dotted(...parts) {
  const line = h('span', { class: 'dotted' },
    parts.filter(Boolean).map((part, index) => [index > 0 && ' ', h('span', {}, part)]));
  fitted.observe(line);
  return line;
}

const ICONS = {
  tonight: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16Zm0 4.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z',
  week: 'M5 6h14v14H5zM5 10.5h14M9 3.5V7M15 3.5V7',
  shopping: 'M4 9h16l-1.6 10.5H5.6zM8.5 9l3-5.5M15.5 9l-3-5.5',
  pantry: 'M6 3.5h12v17H6zM6 10h12M9 6v1.5M9 13v3',
  meals: 'M5 9.5h14V16a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3zM2.5 9.5h19M9.5 6V4M14.5 6V4',
  settings: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4',
  previous: 'M14.5 5.5 8 12l6.5 6.5',
  next: 'M9.5 5.5 16 12l-6.5 6.5',
  edit: 'M5 19l.8-3.8L15.5 5.5l3 3L8.8 18.2zM13.5 7.5l3 3',
  close: 'M6 6l12 12M18 6 6 18',
  more: 'M6 12h.01M12 12h.01M18 12h.01',
};

/** A line icon; decorative, the control it is in carries the label. */
export function icon(name) {
  const create = (tag) => document.createElementNS('http://www.w3.org/2000/svg', tag);
  const path = build(create('path'), { d: ICONS[name] }, []);
  return build(create('svg'), { viewBox: '0 0 24 24', class: 'icon', 'aria-hidden': 'true' }, [path]);
}

/**
 * A title that opens and closes `content`, closed at first. `say` changes the title;
 * `name` tells it apart from others on the screen.
 */
export function folded(name, content) {
  const title = h('span', {});
  const button = h('button', {
    type: 'button', 'aria-expanded': 'false', 'aria-controls': name, 'data-focus': name,
    onclick: everyTap(() => {
      content.hidden = !content.hidden;
      button.setAttribute('aria-expanded', String(!content.hidden));
    }),
  }, title, icon('next'));
  content.id = name;
  content.hidden = true;
  return { element: h('h2', { class: 'fold' }, button), say: (text) => { title.textContent = text; } };
}

/** Radio buttons drawn as one row of choices; `onpick` gets the value. */
export function choices({ name, legend, options, value, onpick }) {
  return h('fieldset', { class: 'choices' },
    h('legend', {}, legend),
    h('div', { class: 'choices-row' }, options.map(([key, label]) =>
      h('label', {},
        h('input', { type: 'radio', name, value: key, checked: key === value, onchange: () => onpick(key) }),
        h('span', {}, label)))));
}

/** An element that is not on the page after this never gets there. */
const NEVER_SHOWN_MS = 5000;

/**
 * Runs `tell` now and twice a second, until `element` leaves the page; then `onGone`.
 * Returns whether that happened already.
 */
export function ticking(element, tell, onGone = () => {}) {
  const since = performance.now();
  let wasShown = false;
  let isGone = false;
  const timer = setInterval(() => {
    if (!element.isConnected && (wasShown || performance.now() - since > NEVER_SHOWN_MS)) {
      isGone = true;
      clearInterval(timer);
      onGone();
      return;
    }
    wasShown ||= element.isConnected;
    tell();
  }, 500);
  tell();
  return () => isGone || (wasShown && !element.isConnected);
}

// What was tapped last. Safari does not give the focus to a tapped button, so a
// closed sheet would not know where to return it.
let tapped = null;
document.addEventListener('click', (event) => {
  // Without a finger or a mouse it is a keyboard, and that needs to see where it is.
  tapped = { button: event.target.closest?.('button, a'), focusVisible: event.detail === 0 };
}, true);

/** A sheet over the screen; resolves when it closes, with the focus where it was opened. */
export function sheet(title, fill) {
  const { button: opener, focusVisible } = tapped ?? {};
  return new Promise((resolve) => {
    const dialog = h('dialog', { class: 'sheet', 'aria-label': title });
    dialog.append(
      h('header', {},
        // It is read out first, and no button starts with a ring around it.
        h('h2', { tabindex: -1, autofocus: true }, title),
        h('button', { type: 'button', class: 'icon-button', 'aria-label': 'Zavřít', onclick: () => dialog.close() }, icon('close'))),
      fill(() => dialog.close()));
    dialog.addEventListener('click', (event) => {
      if (event.target === dialog) dialog.close();
    });
    dialog.addEventListener('close', () => {
      // A notice shown over the sheet outlives it.
      const shown = dialog.querySelector('#notice');
      if (shown) document.body.append(shown);
      dialog.remove();
      if (opener?.isConnected) opener.focus({ preventScroll: true, focusVisible });
      resolve();
    });
    document.body.append(dialog);
    dialog.showModal();
  });
}

/**
 * The first look at what was just drawn: at the part marked `data-look`, which waits
 * for somebody, or else at the top.
 */
export function lookAt(content) {
  const wanted = content.querySelector('[data-look]');
  if (wanted) wanted.scrollIntoView({ block: 'center' });
  else scrollTo(0, 0);
}

/** Closes any open sheet, when the screen under it goes away. */
export function closeSheets() {
  for (const dialog of document.querySelectorAll('dialog[open]')) dialog.close();
}

/**
 * Is there a form or a sheet with something in it that is not saved yet? What is not in
 * its fields, like a turned photo, is marked `data-unsaved`.
 */
export function hasUnsavedInput() {
  return [...document.querySelectorAll('form, dialog[open]')].some((box) =>
    box.querySelector('[data-unsaved]')
    || [...box.querySelectorAll('input, textarea')].some((field) =>
      field.value !== field.defaultValue || field.checked !== field.defaultChecked)
    || [...box.querySelectorAll('select')].some((select) => {
      const original = Math.max(0, [...select.options].findIndex((option) => option.defaultSelected));
      return select.selectedIndex !== original;
    }));
}

let noticeTimer = 0;

/** A short message at the bottom of the screen. */
export function notice(text) {
  const element = document.getElementById('notice');
  // An open sheet covers the rest of the page, so the notice has to be in it.
  const home = document.querySelector('dialog[open]') ?? document.body;
  if (element.parentElement !== home) home.append(element);
  element.textContent = text;
  element.classList.add('shown');
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => element.classList.remove('shown'), 4000);
}
