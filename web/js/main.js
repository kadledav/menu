// Routes, the tab bar and what happens when a screen fails to load.

import { ApiError, Conflict, LoginNeeded, Unreachable, get } from './api.js';
import { keepAlarm } from './alarm.js';
import { isCalledOff, stove } from './cooking.js';
import { closeSheets, h, hasUnsavedInput, icon, lookAt, notice, sheet } from './dom.js';
import { todayHere } from './format.js';
import { forgetHousehold } from './household.js';
import { leave, placeOf } from './place.js';
import { onReturn } from './refresh.js';
import { keepShopping, shop } from './shop.js';
import { keepUpdated } from './update.js';
import { cooking } from './views/cooking.js';
import { help } from './views/help.js';
import { login, loginAgain } from './views/login.js';
import { mealForm, meals, namesForm, tips } from './views/meals.js';
import { pantry } from './views/pantry.js';
import { planning } from './views/planning.js';
import { recipe } from './views/recipe.js';
import { settings } from './views/settings.js';
import { shopping } from './views/shopping.js';
import { tonight, tonightAgain, tonightOffline } from './views/tonight.js';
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
const SHOPPING = 'nakup';
const COOKING = 'varit';
const HELP = 'navod';
/** These have all they need and work without a connection. */
const OFFLINE = [SHOPPING, COOKING, HELP];
/** Nobody is torn away from the stove or from reading at midnight. */
const TIMELESS = [COOKING, HELP];
const ROUTES = [
  [/^$/, '', tonight],
  [/^tyden(?:\/([\d-]+))?$/, 'tyden', week],
  [/^planovani(?:\/([\d-]+))?$/, 'tyden', planning],
  [/^nakup(?:\/([\d-]+))?$/, SHOPPING, shopping],
  [/^doma$/, 'doma', pantry],
  [/^varit\/(\d+)(?:\/(two|family)\/([\d-]+))?$/, COOKING, cooking],
  [/^jidla$/, 'jidla', meals],
  [/^jidla\/nove$/, 'jidla', mealForm],
  [/^jidla\/seznam$/, 'jidla', namesForm],
  [/^jidla\/tipy$/, 'jidla', tips],
  [/^jidla\/(\d+)\/upravit$/, 'jidla', mealForm],
  [/^jidla\/(\d+)(?:\/(two|family)(?:\/([\d-]+))?)?$/, 'jidla', recipe],
  [/^nastaveni$/, 'jidla', settings],
  [/^navod$/, HELP, help],
];

const screen = document.getElementById('screen');
const tabs = document.getElementById('tabs');
let latest = 0;
/** What everything starts with is small; without it there is nothing to wait for. */
const START_TIMEOUT_MS = 6000;
/** After this the page says that it waits. */
const SLOW_MS = 1500;
/** The day the screen was drawn for. */
let shownDay = null;
let isShopping = false;
/** Is it only a message that the screen could not be loaded? */
let isFailed = false;
/** The address of the screen that is shown; null when it is only a message. */
let shownAddress = null;

/** Draws the screen of the address; `gently` leaves it when something is being typed. */
async function show({ gently = false } = {}) {
  const turn = ++latest;
  const address = location.hash.replace(/^#\/?/, '');
  const route = ROUTES.find(([pattern]) => pattern.test(address)) ?? ROUTES[0];
  const [pattern, tab, view] = route;
  const dish = !wasShown && !address && stove();
  // Without a connection nobody knows of any change.
  const plan = dish && await get('/today', SLOW_MS).catch(() => null);
  if (turn !== latest) return;
  if (dish && !(plan && isCalledOff(dish, plan.day))) {
    // The phone was put aside while cooking and the system closed the app.
    wasShown = true;
    location.replace(dish);
    return;
  }
  let content;
  let day = null;
  let error = null;
  const slow = setTimeout(() => {
    if (turn === latest && !gently) put(waitingScreen(tab), tab, address, true);
  }, SLOW_MS);
  try {
    const start = OFFLINE.includes(tab) ? null : await get('/start', START_TIMEOUT_MS);
    day = start?.today ?? todayHere();
    content = await view(start, ...(address.match(pattern) ?? []).slice(1));
  } catch (problem) {
    error = problem;
    content = failed(problem, tab);
  } finally {
    clearTimeout(slow);
  }
  // Another screen was opened meanwhile.
  if (turn !== latest || (gently && hasUnsavedInput())) return;
  const isCold = !wasShown;
  wasShown = true;
  if (isCold && !address && error instanceof Unreachable && shop.known()) {
    // Opened in a shop.
    location.replace(`#/${SHOPPING}`);
    return;
  }
  isFailed = error !== null;
  shownDay = TIMELESS.includes(tab) ? null : day;
  isShopping = tab === SHOPPING;
  put(content, tab, address, isFailed);
}

/** Has any screen been shown since the app was opened? */
let wasShown = false;

/** Shows the screen of the address, or for now only a message in its place. */
function put(content, tab, address, isMessage) {
  // How far the screen that is still there was scrolled.
  if (shownAddress !== null) leave(shownAddress, address, scrollY);
  shownAddress = isMessage ? null : address;
  closeSheets();
  tabs.hidden = content.classList.contains('login') || content.classList.contains('cooking');
  for (const link of tabs.children) {
    if (link.dataset.tab === tab) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  }
  screen.replaceChildren(content);
  screen.focus({ preventScroll: true });
  const { y } = isMessage ? { y: 0 } : placeOf(address);
  if (y) scrollTo(0, y);
  else lookAt(content);
}

const toShopping = (tab) => tab !== SHOPPING
  && h('a', { class: 'button', href: `#/${SHOPPING}` }, 'Otevřít nákup');

const waitingScreen = (tab) => h('section', {},
  h('h1', {}, 'Načítám'),
  h('p', {}, 'Spojení je pomalé.', tab !== SHOPPING && ' Nákupní seznam funguje i\u00a0bez něj.'),
  h('div', { class: 'actions' }, toShopping(tab)));

function failed(error, tab) {
  if (error instanceof LoginNeeded) return login(show);
  if (error instanceof Unreachable) {
    const kept = tab === '' && tonightOffline(() => show());
    if (kept) return kept;
    return h('section', {},
      h('h1', {}, 'Bez spojení'),
      h('p', {}, tab === SHOPPING
        ? 'Tenhle seznam v\u00a0telefonu není. Otevřete ho jednou doma a\u00a0pak bude fungovat i\u00a0bez spojení.'
        : 'Tahle část aplikace potřebuje spojení se serverem. Nákupní seznam funguje i\u00a0bez něj.'),
      h('div', { class: 'actions' },
        h('button', { class: 'primary', onclick: () => show() }, 'Zkusit znovu'),
        toShopping(tab)),
      h('p', {}, h('a', { href: `#/${HELP}` }, 'Jak to funguje')));
  }
  if (!(error instanceof ApiError)) console.error(error);
  return h('section', {},
    h('h1', {}, 'Nejde to načíst'),
    h('p', {}, error instanceof ApiError ? error.message : 'V aplikaci nastala chyba.'),
    h('button', { class: 'primary', onclick: () => show() }, 'Zkusit znovu'));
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

/**
 * Whoever comes back to the page. Left open over midnight it still offers yesterday's
 * dinner, and the other phone may have changed the one of today. False when the server did
 * not answer.
 */
async function checkDay() {
  if (!shownDay) return true;
  if (isShopping) {
    // On Monday the app may still show the list of the last week, and the server
    // may be out of reach. What is being typed has to stay.
    if (todayHere() !== shownDay && !hasUnsavedInput()) await show({ gently: true });
    return true;
  }
  const start = await get('/start').catch(() => null);
  if (!start) return false;
  if (start.today !== shownDay) await show({ gently: true });
  else if (shownAddress === '') await tonightAgain();
  return true;
}
const checkAgain = onReturn(checkDay);
addEventListener('online', () => (isFailed ? show({ gently: true }) : checkAgain()));

// Safari on iOS 26 may leave the tab bar shifted once the keyboard is gone; any
// scrolling puts it back.
globalThis.visualViewport?.addEventListener('resize', () => {
  const { height, offsetTop, scale } = visualViewport;
  if (scale === 1 && offsetTop > 0 && height >= innerHeight - 1) {
    scrollBy(0, -1);
    scrollBy(0, 1);
  }
});

// Safari may stay scrolled past the end of a page that got shorter. The tab bar is drawn
// in its place then, but taps on it go to the empty page under it.
new ResizeObserver(() => {
  const end = Math.max(0, document.documentElement.scrollHeight - innerHeight);
  if (scrollY > end) scrollTo({ top: end, behavior: 'instant' });
}).observe(document.body);

tabs.append(...TABS.map(([address, label, image]) =>
  h('a', { href: `#/${address}`, 'data-tab': address }, icon(image), h('span', {}, label))));
addEventListener('hashchange', () => show());
// Where a screen was left is kept in place.js; the browser would move the one before.
history.scrollRestoration = 'manual';
keepUpdated();
keepAlarm();
keepShopping(() => {
  // Another tab logged out. What is on the screen must not be written down again.
  forgetHousehold();
  closeSheets();
  screen.replaceChildren();
  show();
});
show();
