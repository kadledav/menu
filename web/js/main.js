// Routes, the tab bar and what happens when a screen fails to load.

import { ApiError, Conflict, LoginNeeded, get } from './api.js';
import { closeSheets, h, hasUnsavedInput, icon, notice, sheet } from './dom.js';
import { login, loginAgain } from './views/login.js';
import { mealForm, meals, namesForm, tips } from './views/meals.js';
import { pantry } from './views/pantry.js';
import { planning } from './views/planning.js';
import { recipe } from './views/recipe.js';
import { settings } from './views/settings.js';
import { shopping } from './views/shopping.js';
import { tonight } from './views/tonight.js';
import { week } from './views/week.js';

const TABS = [
  ['', 'Dnes', 'tonight'],
  ['tyden', 'Týden', 'week'],
  ['nakup', 'Nákup', 'shopping'],
  ['doma', 'Doma', 'pantry'],
  ['jidla', 'Jídla', 'meals'],
];

// Pattern of the address, the tab it belongs to and its screen. A screen gets
// what the pattern caught and returns its content.
const ROUTES = [
  [/^$/, '', tonight],
  [/^tyden(?:\/([\d-]+))?$/, 'tyden', week],
  [/^planovani(?:\/([\d-]+))?$/, 'tyden', planning],
  [/^nakup(?:\/([\d-]+))?$/, 'nakup', shopping],
  [/^doma$/, 'doma', pantry],
  [/^jidla$/, 'jidla', meals],
  [/^jidla\/nove$/, 'jidla', mealForm],
  [/^jidla\/seznam$/, 'jidla', namesForm],
  [/^jidla\/tipy$/, 'jidla', tips],
  [/^jidla\/(\d+)\/upravit$/, 'jidla', mealForm],
  [/^jidla\/(\d+)(?:\/(two|family)(?:\/([\d-]+))?)?$/, 'jidla', recipe],
  [/^nastaveni$/, 'jidla', settings],
];

const screen = document.getElementById('screen');
const tabs = document.getElementById('tabs');
let latest = 0;
/** The day the screen was drawn for. */
let shownDay = null;

/** Draws the screen of the address; `gently` leaves it when something is being typed. */
async function show({ gently = false } = {}) {
  const turn = ++latest;
  const address = location.hash.replace(/^#\/?/, '');
  const route = ROUTES.find(([pattern]) => pattern.test(address)) ?? ROUTES[0];
  const [pattern, tab, view] = route;
  let content;
  let day = null;
  try {
    const start = await get('/start');
    day = start.today;
    content = await view(start, ...(address.match(pattern) ?? []).slice(1));
  } catch (error) {
    content = failed(error);
  }
  // Another screen was opened meanwhile.
  if (turn !== latest || (gently && hasUnsavedInput())) return;
  shownDay = day;
  closeSheets();
  tabs.hidden = content.classList.contains('login');
  for (const link of tabs.children) {
    if (link.dataset.tab === tab) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  }
  screen.replaceChildren(content);
  screen.focus({ preventScroll: true });
  scrollTo(0, 0);
}

function failed(error) {
  if (error instanceof LoginNeeded) return login(show);
  if (!(error instanceof ApiError)) console.error(error);
  return h('section', {},
    h('h1', {}, 'Nejde to načíst'),
    h('p', {}, error instanceof ApiError ? error.message : 'V aplikaci nastala chyba.'),
    h('button', { class: 'primary', onclick: show }, 'Zkusit znovu'));
}

// Errors of actions (saving, picking) that a screen did not handle itself.
addEventListener('unhandledrejection', (event) => {
  if (!(event.reason instanceof ApiError)) return;
  event.preventDefault();
  if (event.reason instanceof LoginNeeded) logInAgain();
  else if (event.reason instanceof Conflict) show().then(() => notice(event.reason.message));
  else notice(event.reason.message);
});

let loggingIn = false;

/** The login ran out. What is typed on the screen must survive it. */
async function logInAgain() {
  if (loggingIn) return;
  if (!hasUnsavedInput()) {
    await show();
    return;
  }
  loggingIn = true;
  await sheet('Přihlášení', loginAgain);
  loggingIn = false;
}

/** A page left open over midnight still offers yesterday's dinner. */
async function checkDay() {
  if (document.hidden || !shownDay) return;
  // A phone that just woke up may not be online yet; `online` tries again.
  const start = await get('/start').catch(() => null);
  if (start && start.today !== shownDay) await show({ gently: true });
}
document.addEventListener('visibilitychange', checkDay);
addEventListener('online', checkDay);

// Safari on iOS 26 may leave the tab bar shifted once the keyboard is gone; any
// scrolling puts it back.
globalThis.visualViewport?.addEventListener('resize', () => {
  const { height, offsetTop, scale } = visualViewport;
  if (scale === 1 && offsetTop > 0 && height >= innerHeight - 1) {
    scrollBy(0, -1);
    scrollBy(0, 1);
  }
});

tabs.append(...TABS.map(([address, label, image]) =>
  h('a', { href: `#/${address}`, 'data-tab': address }, icon(image), h('span', {}, label))));
addEventListener('hashchange', show);
show();
