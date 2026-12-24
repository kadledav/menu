// The shopping between this phone and the server. The page shows the last list the
// server sent together with the changes made here since; both are kept in the
// browser, so it works without a connection and catches up later.

import { ApiError, LoginNeeded, Outdated, Unreachable, get, post } from './api.js';
import { queueIn } from './changes.js';

const PAGES = 'menu-shopping';
/** Changes with the shape of a page; one of another shape is thrown away. */
const SHAPE = 1;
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

/** Random also on a page that is not from https, where randomUUID is missing. */
const randomId = () => [...crypto.getRandomValues(new Uint8Array(12))]
  .map((byte) => byte.toString(16).padStart(2, '0')).join('');

/**
 * `main` is the list that opens under the tab, `other` one that somebody looked at
 * by its week. A list that may not know of the last changes is not kept.
 */
export function shopWith({ storage, api, newId = randomId }) {
  const queue = queueIn(storage, newId);
  let pages = readPages();
  /** What is on the screen: `{ week, slot, update, refused }`. */
  let view = null;
  /** The last changes the server got, with the number of the list they are in. */
  let landed = [];
  /** Why the server does not have everything: offline, login, version, trouble. */
  let problem = null;
  let isSlow = false;
  let isLoggedOut = false;

  function readPages() {
    try {
      const kept = JSON.parse(storage.getItem(PAGES));
      if (kept?.shape === SHAPE) return { main: kept.main ?? null, other: kept.other ?? null };
    } catch { /* nothing, or something broken */ }
    return { main: null, other: null };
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

  const status = () => ({
    problem, isSlow, waiting: queue.all().length, isSafe: queue.isSafe(),
  });
  const tell = (page = null) => view?.update({ status: status(), page });

  /**
   * Keeps a page the server has just sent and shows it. Only then may the changes
   * that are in it be forgotten: the app can be closed at any moment.
   */
  async function accept(page, slot, sent = []) {
    if (slot === 'main') {
      pages = { main: page, other: null };
    } else {
      pages = { main: pages.main?.stamp === page.stamp ? pages.main : null, other: page };
    }
    keepPages();
    const got = queue.all().filter(({ id }) => sent.includes(id)).map((entry) => ({ entry, stamp: page.stamp }));
    landed = [...landed, ...got].slice(-MOST_LANDED);
    queue.settle(sent);
    if (view?.slot === slot) {
      view.week = page.monday;
      tell(page);
    }
    if (!pages.main) {
      // The list under the tab must not miss what this one knows.
      const main = await api.get('/shopping', TIMEOUT_MS).catch(() => null);
      if (main && !pages.main) {
        pages = { ...pages, main };
        keepPages();
      }
    }
  }

  /** Sends what waits and asks for the list, until there is nothing to send. */
  async function exchange() {
    for (;;) {
      const before = queue.settled();
      const changes = queue.take(AT_ONCE);
      const { week = null, slot = 'main' } = view ?? {};
      const timer = setTimeout(() => {
        isSlow = changes.length > 0;
        if (isSlow) tell();
      }, SLOW_MS);
      let answer;
      try {
        answer = changes.length
          ? await api.post('/shopping/changes', { week, changes }, TIMEOUT_MS)
          : await api.get(week ? `/shopping/${week}` : '/shopping', TIMEOUT_MS);
      } catch (error) {
        failed(error);
        return;
      } finally {
        clearTimeout(timer);
        isSlow = false;
      }
      problem = null;
      isLoggedOut = false;
      // Another tab sent something that this answer may not know of.
      // What was sent now goes again; the server knows it by name.
      if (queue.settled() !== before) continue;
      const { refused = [], ...page } = answer;
      if (refused.length) view?.refused(refused.map(({ message }) => message));
      await accept(page, slot, changes.map(({ id }) => id));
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

  return {
    sync,
    status,
    /** Changes that are not in this list, which may not be the latest one. */
    entries: (page) => [
      ...landed.filter(({ stamp }) => stamp > page.stamp).map(({ entry }) => entry), ...queue.all(),
    ],
    isWaiting: () => queue.all().length > 0,
    isWatched: () => view !== null,

    /** The last known list: of a week, or the one that opens under the tab. */
    known(week) {
      if (!week) return pages.main ?? pages.other;
      return [pages.main, pages.other].find((page) => page?.monday === week) ?? null;
    },

    /** Shows the list of a week from now on; without one that under the tab. */
    watch(week, { update, refused }) {
      const slot = !week || pages.main?.monday === week ? 'main' : 'other';
      view = { week: week ?? null, slot, update, refused };
      isLoggedOut = false;
    },

    /** Stays with a week that is on the screen, whichever the server would open. */
    stay(week) {
      if (view) view.week = week;
    },

    leave() {
      view = null;
    },

    /** Makes a change here at once and tells the server as soon as it can. */
    change(change, shown) {
      const isAdded = change.kind === 'add';
      const page = this.known(view?.week);
      const known = isAdded && {
        stamp: page?.stamp ?? 0,
        sent: queue.all().filter((entry) => entry.change.kind === 'tick').map(({ id }) => id),
      };
      return queue.add(isAdded ? { ...change, known } : change, shown);
    },

    /** The last step of the shopping. Needs the server: food moves to Doma. */
    async putAway(week, basket) {
      await sync();
      return inTurn(async () => {
        if (queue.all().length || problem) throw new Unreachable();
        const page = await api.post(`/shopping/${week}/stock`, basket, TIMEOUT_MS);
        await accept(page, view?.slot ?? 'main');
        return page;
      });
    },

    /** Another tab changed what both of them share. */
    heard(key) {
      if (key === PAGES) {
        pages = readPages();
        tell(view && pages[view.slot]?.monday === view.week ? pages[view.slot] : null);
      } else if (queue.isAbout(key)) {
        tell();
      }
    },

    /** Before a logout: nothing that waits may get lost. */
    async finish() {
      await sync();
      if (queue.all().length) throw new Unreachable();
    },

    /** After a logout nothing of the household stays here. */
    forget() {
      queue.drop();
      landed = [];
        pages = { main: null, other: null };
      try {
        storage.removeItem(PAGES);
      } catch { /* nothing was stored */ }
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

/** Keeps the list on the screen fresh, and sends what waits from any screen. */
export function keepShopping() {
  const look = () => {
    if (!document.hidden && (shop.isWatched() || shop.isWaiting())) shop.sync();
  };
  setInterval(look, EVERY_MS);
  document.addEventListener('visibilitychange', look);
  addEventListener('online', look);
  addEventListener('storage', ({ key }) => shop.heard(key));
}
