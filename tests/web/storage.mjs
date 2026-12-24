// A stand-in for localStorage, which Node does not have.

/** Like localStorage; `limit` is how many entries fit in. */
export function storageOf({ limit = Infinity, isBroken = false } = {}) {
  const kept = new Map();
  const guard = () => {
    if (storage.isBroken) throw new Error('forbidden');
  };
  const storage = {
    limit,
    isBroken,
    kept,
    get length() { guard(); return kept.size; },
    key: (index) => { guard(); return [...kept.keys()][index] ?? null; },
    getItem: (key) => { guard(); return kept.get(key) ?? null; },
    setItem: (key, value) => {
      guard();
      if (!kept.has(key) && kept.size >= storage.limit) throw new Error('full');
      kept.set(key, value);
    },
    removeItem: (key) => { guard(); kept.delete(key); },
  };
  return storage;
}
