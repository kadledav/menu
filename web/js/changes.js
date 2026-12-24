// Changes of the shopping that the server does not know yet. They are kept in the
// browser until it says that it has them, so they survive a lost connection and a
// closed app.
//
// Each has a name of its own by which the server makes it only once, however many
// times it is sent. Their order comes from numbers, not from the clock, which may
// be set back. Each is stored on its own, so two tabs never write one over the
// other.

const PREFIX = 'menu-change:';
const SETTLED = 'menu-changes-settled';
/** What an `untick` takes back. */
const TAKEN_BACK = ['tick', 'always', 'buy', 'still'];

/**
 * `storage` is like localStorage; what it cannot hold is kept as long as the page
 * lives. `newId` gives a random name.
 */
export function queueIn(storage, newId) {
  /** Entries that could not be stored, by id. */
  const memory = new Map();
  /** Those the server may have got, also when that could not be stored. */
  const tried = new Set();
  let settledHere = 0;
  /** The number of the newest change this page has seen. */
  let highest = 0;

  const read = (key) => {
    try {
      return storage.getItem(key);
    } catch {
      return null;
    }
  };
  const forget = (id) => {
    memory.delete(id);
    try {
      storage.removeItem(PREFIX + id);
    } catch { /* it was not there */ }
  };
  const keep = (entry) => {
    try {
      storage.setItem(PREFIX + entry.id, JSON.stringify(entry));
      memory.delete(entry.id);
    } catch {
      // A stored version of it would be an older one.
      forget(entry.id);
      memory.set(entry.id, entry);
    }
  };

  const keys = () => {
    try {
      return Array.from({ length: storage.length }, (_, index) => storage.key(index))
        .filter((key) => key?.startsWith(PREFIX));
    } catch {
      return [];
    }
  };
  const stored = (key) => {
    try {
      const entry = JSON.parse(read(key));
      if (PREFIX + entry.id === key && Number.isFinite(entry.number) && entry.change?.kind) return entry;
    } catch { /* broken, see below */ }
    forget(key.slice(PREFIX.length));
    return null;
  };

  /** All of them, the oldest first: `{ id, number, tried, change, shown }`. */
  const all = () => [...keys().map(stored).filter(Boolean), ...memory.values()]
    .sort((one, other) => one.number - other.number || (one.id < other.id ? -1 : 1));

  const wasTried = (entry) => entry.tried || tried.has(entry.id);

  /**
   * Makes a change that takes back something the server cannot know yet, without
   * telling it. Returns what is left to be told, or null.
   */
  const shortened = (change, entries) => {
    const untold = entries.filter((entry) => !wasTried(entry));
    const find = (kind, id) => untold.find((entry) => entry.change.kind === kind && entry.id === id);
    if (change.kind === 'untick') {
      const taken = change.marks.filter((mark) => TAKEN_BACK.some((kind) => find(kind, mark)));
      taken.forEach(forget);
      const marks = change.marks.filter((mark) => !taken.includes(mark));
      return marks.length ? { ...change, marks } : null;
    }
    if (change.kind === 'remove') {
      const taken = change.ids.filter((id) => find('add', id));
      taken.forEach(forget);
      const ids = change.ids.filter((id) => !taken.includes(id));
      return ids.length ? { ...change, ids } : null;
    }
    if (change.kind === 'edit' && change.ids.length === 1) {
      const added = find('add', change.ids[0]);
      if (added) {
        keep({ ...added, change: { ...added.change, text: change.text } });
        return null;
      }
    }
    return change;
  };

  return {
    all,

    /**
     * Adds a change, or takes back an earlier one that was not sent yet. `shown`
     * stays here: what the page needs to show it. Returns its id.
     */
    add(change, shown = null) {
      const entries = all();
      const rest = shortened(change, entries);
      if (!rest) return null;
      const id = newId();
      highest = Math.max(highest, entries.at(-1)?.number ?? 0) + 1;
      keep({ id, number: highest, tried: false, change: rest, shown });
      return id;
    },

    /** The oldest ones to be sent. From now on the server may know them. */
    take(most) {
      return all().slice(0, most).map((entry) => {
        tried.add(entry.id);
        if (!entry.tried) keep({ ...entry, tried: true });
        return { ...entry.change, id: entry.id };
      });
    },

    /** The server has these. */
    settle(ids) {
      if (!ids.length) return;
      ids.forEach((id) => {
        forget(id);
        tried.delete(id);
      });
      settledHere += 1;
      try {
        storage.setItem(SETTLED, String((Number(read(SETTLED)) || 0) + 1));
      } catch { /* other tabs learn of it from the server a bit later */ }
    },

    /**
     * Changes whenever the server got something, from any tab. An answer asked for
     * before that may not know of it.
     */
    settled: () => `${read(SETTLED)}:${settledHere}`,

    /** Would all of them survive the end of the page? */
    isSafe: () => memory.size === 0,

    /** Forgets everything, also what was not sent. */
    drop() {
      all().forEach(({ id }) => forget(id));
      try {
        storage.removeItem(SETTLED);
      } catch { /* nothing was stored */ }
    },

    /** Is it the storage of the queue that another tab has just changed? */
    isAbout: (key) => key === null || key === SETTLED || key.startsWith(PREFIX),
  };
}
