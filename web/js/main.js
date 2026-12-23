// Routes, the tab bar and what happens when a screen fails to load.

import { ApiError, LoginNeeded, get } from './api.js';
import { closeSheets, h, icon, notice } from './dom.js';
import { login } from './views/login.js';
import { mealForm, meals, namesForm } from './views/meals.js';
import { pantry } from './views/pantry.js';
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
  [/^nakup(?:\/([\d-]+))?$/, 'nakup', shopping],
  [/^doma$/, 'doma', pantry],
  [/^jidla$/, 'jidla', meals],
  [/^jidla\/nove$/, 'jidla', mealForm],
  [/^jidla\/seznam$/, 'jidla', namesForm],
  [/^jidla\/(\d+)\/upravit$/, 'jidla', mealForm],
  [/^jidla\/(\d+)(?:\/(two|family))?$/, 'jidla', recipe],
  [/^nastaveni$/, 'jidla', settings],
];

const screen = document.getElementById('screen');
const tabs = document.getElementById('tabs');
let latest = 0;

async function show() {
  const turn = ++latest;
  const address = location.hash.replace(/^#\/?/, '');
  const route = ROUTES.find(([pattern]) => pattern.test(address)) ?? ROUTES[0];
  const [pattern, tab, view] = route;
  let content;
  try {
    const start = await get('/start');
    content = await view(start, ...(address.match(pattern) ?? []).slice(1));
  } catch (error) {
    content = failed(error);
  }
  // Another screen was opened meanwhile.
  if (turn !== latest) return;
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
  if (event.reason instanceof LoginNeeded) show();
  else notice(event.reason.message);
});

tabs.append(...TABS.map(([address, label, image]) =>
  h('a', { href: `#/${address}`, 'data-tab': address }, icon(image), h('span', {}, label))));
addEventListener('hashchange', show);
show();
