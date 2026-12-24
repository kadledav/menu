// The shopping between this phone and the server. The page shows the last list the
// server sent together with the changes made here since; both are kept in the
// browser, so it works without a connection and catches up later. The list of the
// next week stays here too: Monday may begin in a shop.

import { ApiError, LoginNeeded, Outdated, Unreachable, get, post } from './api.js';
import { queueIn } from './changes.js';
import { addDays, mondayOf, todayHere } from './format.js';
import { leftForDinners, linesOf, putAwayOf } from './lines.js';

const PAGES = 'menu-shopping';
/** Written for a moment, so that other tabs hear of a logout. */
const LOGOUT = 'menu-logout';
/** Changes with the shape of a page; one of another shape is thrown away. */
const SHAPE = 2;
/** In a shop it is better to wait shortly and try again. */
const TIMEOUT_MS = 8000;
/** A lot of taps, and still a small message. */
const AT_ONCE = 50;
const EVERY_MS = 15_000;
/** More than anybody ticks before the page shows a newer list. */
const MOST_LANDED = 200;
/** Sending that takes longer than this is mentioned. */
const SLOW_MS = 2000;

const PROBLEMS = [[Unreachable, 'offline'], [LoginNeeded, 'login'], [Outdated, 'version']];

/** Is it a list from this app? Another JSON may come from a proxy or an older server. */
const isList = (page) => typeof page?.monday === 'string' && typeof page.stamp === 'number'
  && ['items', 'offered', 'departments', 'not_put_away', 'without_ingredients'].every((part) => Array.isArray(page[part]));

const NOTHING = { main: null, lists: [], landed: [], tonight: null, chosen: null };

/** Random also on a page that is not from https, where randomUUID is missing. */
const randomId = () => [...crypto.getRandomValues(new Uint8Array(12))]
  .map((byte) => byte.toString(16).padStart(2, '0')).join('');

/** `today` gives the day by the clock of the phone. */
export function shopWith({ storage, api, newId = randomId, today = todayHere }) {
  const queue = queueIn(storage, newId);
  /**
   * The kept lists, the newest first, Monday of the one that opens under the tab,
   * and the last changes the server got with the number of the list they are in:
   * a list from before them is shown together with them. `tonight` is the day for
   * which only the shopping for tonight is shown. `chosen` is the week whose list was
   * opened from the plan here, and the day: this phone stays with it that day.
   */
  let pages = readPages();
  /** The week just opened from the plan, until its list is on the screen. */
  let opened = null;
  /** Weeks whose lists are to be asked for again. */
  const due = new Set();
  /** What is on the screen: `{ week, slot, update, refused }`. */
  let view = null;
  /** What the server refused while no list was on the screen. */
  let untold = [];
  /** After a logout nothing is written until the server gives a list again. */
  let isClosed = false;
  /** Grows with every logout: an answer asked for before one is not for this phone. */
  let logouts = 0;
  /** Why the server does not have everything: offline, login, version, trouble. */
  let problem = null;
  let isSlow = false;
  let isLoggedOut = false;

  function readPages() {
    try {
      const kept = JSON.parse(storage.getItem(PAGES));
      if (kept?.shape === SHAPE && kept.lists.every(isList)) {
        const { main, lists, landed, tonight = null, chosen = null } = kept;
        return { main, lists, landed, tonight, chosen };
      }
    } catch { /* nothing, or something broken */ }
    return NOTHING;
  }

  function keepPages() {
    try {
      storage.setItem(PAGES, JSON.stringify({ shape: SHAPE, ...pages }));
    } catch {
      // Rather none than an old one.
      try {
        storage.removeItem(PAGES);
      } catch { /* nothing can be stored at all */ }
    }
  }

  const listOf = (week) => pages.lists.find((page) => page.monday === week) ?? null;
  const isOver = (week) => addDays(week, 7) <= today();
  const thisWeek = () => mondayOf(today());
  const chosen = () => (pages.chosen?.day === today() ? pages.chosen.week : null);
  /** Where the list that opens under the tab is. */
  const underTab = () => (chosen() ? `/shopping/${chosen()}` : '/shopping');
  const entriesOf = (page) => [
    ...pages.landed.filter(({ stamp }) => stamp > page.stamp).map(({ entry }) => entry), ...queue.all(),
  ];
  /** The later list that was opened from the plan today, on whichever phone. */
  const laterOpened = ({ monday, today: day, opened: week }) => (
    week > monday && day === today() && monday === thisWeek() ? week : null);
  /** Is it worth keeping: under the tab, or of this week or the next one? */
  const isKept = (week, main) => week === main || (!isOver(week) && week <= addDays(today(), 7));

  const status = () => ({
    problem, isSlow, waiting: queue.all().length, isSafe: queue.isSafe(),
  });
  const tell = (page = null) => view?.update({ status: status(), page });
  /** A list the server answers with. Anything else is as good as no answer. */
  const ask = async (answer) => {
    const page = await answer;
    if (!isList(page)) throw new Unreachable();
    return page;
  };

  /**
   * Keeps a page the server has just sent and shows it. Only then may the changes
   * that are in it, `sent`, be forgotten: the app can be closed at any moment.
   * With `isAll` the other lists changed too, though nothing in them tells. The
   * screen may show another week by now than `asked`, the one this answers.
   */
  async function accept(page, asked, { sent = [], isAll = false } = {}) {
    const { slot } = asked;
    const main = slot === 'main' ? page.monday : pages.main;
    const others = pages.lists.filter((one) => one.monday !== page.monday && isKept(one.monday, main));
    for (const one of others) if (one.stamp !== page.stamp || isAll) due.add(one.monday);
    due.delete(page.monday);
    const got = queue.all().filter(({ id }) => sent.includes(id)).map((entry) => ({ entry, stamp: page.stamp }));
    // When the server is back at an older state, what it got since is gone.
    const before = pages.landed.some(({ stamp }) => stamp > page.stamp) ? [] : pages.landed;
    pages = { ...pages, main, lists: [page, ...others], landed: [...before, ...got].slice(-MOST_LANDED) };
    keepPages();
    // What is left to buy this week is said above a later list.
    if (thisWeek() < main && !listOf(thisWeek())) due.add(thisWeek());
    queue.settle(sent);
    if (view && view === asked.view && [asked.week, page.monday].includes(view.week)) {
      view.week = page.monday;
      tell(page);
    }
    await renew();
  }

  /** Asks for the other lists: they must not miss what the one on the screen knows. */
  async function renew() {
    const before = logouts;
    const isAny = due.size > 0;
    while (due.size) {
      const [week] = due;
      const isMain = week === pages.main;
      if (!isKept(week, pages.main)) {
        due.delete(week);
        continue;
      }
      // Without an answer it is tried again after the next one.
      const page = await ask(api.get(isMain ? underTab() : `/shopping/${week}`, TIMEOUT_MS)).catch(() => null);
      if (!page || logouts !== before) return;
      due.delete(page.monday);
      // Another one may open under the tab now. This one is asked for by its week then.
      const main = isMain ? page.monday : pages.main;
      pages = { ...pages, main, lists: [page, ...pages.lists.filter(({ monday }) => monday !== page.monday)] };
      keepPages();
    }
    if (isAny) tell();
  }

  /** Sends what waits and asks for the list, until there is nothing to send. */
  async function exchange() {
    const started = logouts;
    for (;;) {
      const before = queue.settled();
      const changes = queue.take(AT_ONCE);
      const asked = { view, week: view?.week ?? null, slot: view?.slot ?? 'main' };
      const week = asked.week ?? chosen();
      const timer = setTimeout(() => {
        isSlow = changes.length > 0;
        if (isSlow) tell();
      }, SLOW_MS);
      let answer;
      try {
        answer = await ask(changes.length
          ? api.post('/shopping/changes', { week, changes }, TIMEOUT_MS)
          : api.get(week ? `/shopping/${week}` : underTab(), TIMEOUT_MS));
      } catch (error) {
        if (logouts === started) failed(error);
        return;
      } finally {
        clearTimeout(timer);
        isSlow = false;
      }
      if (logouts !== started) return;
      isClosed = false;
      problem = null;
      isLoggedOut = false;
      // Another tab sent something that this answer may not know of.
      // What was sent now goes again; the server knows it by name.
      if (queue.settled() !== before) continue;
      const { refused = [], ...page } = answer;
      const messages = refused.map(({ message }) => message);
      if (!view) untold.push(...messages);
      else if (messages.length) view.refused(messages);
      await accept(page, asked, { sent: changes.map(({ id }) => id) });
      if (!queue.all().length) return;
    }
  }

  function failed(error) {
    if (!(error instanceof ApiError)) throw error;
    problem = PROBLEMS.find(([kind]) => error instanceof kind)?.[1] ?? 'trouble';
    tell();
    if (error instanceof Outdated) throw error;
    // Asked for once; the changes wait for it.
    if (error instanceof LoginNeeded && !isLoggedOut) {
      isLoggedOut = true;
      throw error;
    }
  }

  // One conversation at a time. Whoever asks while one runs waits for the next.
  let turn = Promise.resolve();
  let next = null;
  const inTurn = (work) => {
    const done = turn.then(work);
    turn = done.catch(() => {});
    // An error that whoever asked does not handle has to be heard of.
    return done.then((result) => result);
  };
  const sync = () => {
    next ??= inTurn(() => {
      next = null;
      return exchange();
    });
    return next;
  };

  /** It is told only once. */
  const takeRefused = () => {
    const messages = untold;
    untold = [];
    return messages;
  };

  const close = () => {
    isClosed = true;
    logouts += 1;
    view = null;
    queue.drop();
    untold = [];
    due.clear();
    pages = NOTHING;
  };

  return {
    sync,
    status,
    /** Changes that are not in this list, which may not be the latest one. */
    entries: entriesOf,
    isWaiting: () => queue.all().length > 0,
    isWatched: () => view !== null,

    /**
     * The last known list: of a week, or the one that opens under the tab. The server
     * chooses that one the same way, but it may not be heard: a later list opens when
     * it was opened from the plan here, or when this week lacks nothing.
     */
    known(week) {
      if (week) return listOf(week);
      if (chosen() && listOf(chosen())) return listOf(chosen());
      const main = listOf(pages.main);
      const current = listOf(thisWeek());
      if (current && (!main || isOver(main.monday) || main.monday > current.monday)
        && leftForDinners(linesOf(current, entriesOf(current)))) return current;
      // A new week began and the server could not say so.
      const one = (main && isOver(main.monday) && current) || (main ?? pages.lists[0] ?? null);
      const later = one && laterOpened(one);
      if (later && listOf(later) && !leftForDinners(linesOf(one, entriesOf(one)))) return listOf(later);
      return one;
    },

    /** The list of this week, when this later one is under the tab in its place. */
    passedBy: ({ monday }) => (thisWeek() < monday && pages.main === monday ? listOf(thisWeek()) : null),

    laterOpened,

    /** Is only the shopping for tonight to be shown? Tomorrow it is not any more. */
    isOnlyTonight: () => pages.tonight === today(),

    showOnlyTonight(isOnly) {
      if (isClosed) return;
      pages = { ...pages, tonight: isOnly ? today() : null };
      keepPages();
    },

    /** The list of a week is opened from the plan: for today it is under the tab here. */
    open(week, day) {
      if (isClosed) return;
      pages = { ...pages, main: listOf(week) ? week : pages.main, chosen: { week, day: today() } };
      keepPages();
      opened = week;
      queue.add({ kind: 'open', week, day });
    },

    /** Shows the list of a week from now on; without one that under the tab. */
    watch(week, { update, refused }) {
      const slot = !week || [pages.main, opened].includes(week) ? 'main' : 'other';
      opened = null;
      // The plan may have changed since they came.
      for (const { monday } of pages.lists) due.add(monday);
      view = { week: week ?? null, slot, update, refused };
      isLoggedOut = false;
      const messages = takeRefused();
      if (messages.length) refused(messages);
    },

    /** Stays with a week that is on the screen, whichever the server would open. */
    stay(week) {
      if (view) view.week = week;
    },

    leave() {
      view = null;
    },

    /** What the server refused, for a screen without a list. */
    takeRefused,

    /** Makes a change here at once and tells the server as soon as it can. */
    change(change, shown) {
      return isClosed ? null : queue.add(change, shown);
    },

    /** The last step of the shopping. Needs the server: food moves to Doma. */
    async putAway(week, basket) {
      await sync();
      return inTurn(async () => {
        if (queue.all().length || problem) throw new Unreachable();
        const before = logouts;
        const asked = { view, week, slot: view?.slot ?? 'main' };
        const page = await ask(api.post(`/shopping/${week}/stock`, basket, TIMEOUT_MS));
        if (logouts === before) await accept(page, asked, { isAll: true });
        return page;
      });
    },

    /**
     * The same for the food of another week, whose list is not on the screen. What was
     * added by hand is in the basket of the list there, too, and stays in it.
     */
    async tidy(week) {
      await sync();
      await inTurn(async () => {
        if (queue.all().length || problem) throw new Unreachable();
        const before = logouts;
        const { keys } = putAwayOf(linesOf(await ask(api.get(`/shopping/${week}`, TIMEOUT_MS)), []));
        const page = await ask(api.post(`/shopping/${week}/stock`, { keys, own: [] }, TIMEOUT_MS));
        if (logouts === before) await accept(page, { view: null, week, slot: 'other' }, { isAll: true });
      });
      await sync();
    },

    /** Another tab changed what both of them share. Tells whether it logged out. */
    heard(key) {
      if (key === LOGOUT) {
        close();
        return true;
      }
      if (key === PAGES) {
        pages = readPages();
        tell(view && listOf(view.week));
      } else if (queue.isAbout(key)) {
        tell();
      }
      return false;
    },

    /** Before a logout: nothing that waits may get lost. */
    async finish() {
      await sync();
      if (queue.all().length) throw new Unreachable();
    },

    /** After a logout nothing of the household stays here. */
    forget() {
      close();
      try {
        storage.removeItem(PAGES);
        storage.setItem(LOGOUT, '1');
        storage.removeItem(LOGOUT);
      } catch { /* nothing was stored */ }
    },

    /** Somebody logged in here. */
    begin() {
      isClosed = false;
    },
  };
}

/** Where even reading the storage is forbidden, the page has to do without. */
function browserStorage() {
  try {
    return globalThis.localStorage;
  } catch {
    return undefined;
  }
}

export const shop = shopWith({ storage: browserStorage(), api: { get, post } });

/**
 * Keeps the list on the screen fresh, and sends what waits from any screen.
 * `onLogout` is called when another tab logs out.
 */
export function keepShopping(onLogout) {
  const look = () => {
    if (!document.hidden && (shop.isWatched() || shop.isWaiting())) shop.sync();
  };
  setInterval(look, EVERY_MS);
  document.addEventListener('visibilitychange', look);
  addEventListener('online', look);
  addEventListener('storage', ({ key }) => {
    if (shop.heard(key)) onLogout();
  });
}
