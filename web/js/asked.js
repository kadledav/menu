// The dinners that are offered at once, until somebody decides. They are the same after a
// look at the week, and also when the phone closed the app behind the messages they were
// sent by. What is known of each may change meanwhile, so only which ones they are is kept.

const KEY = 'menu-asked';
/** Changes with the shape of what is stored; another one is thrown away. */
const VERSION = 1;

/** "Co dnes k večeři: Guláš, Kari, nebo Pizza?" */
export function asking(names) {
  const last = names.at(-1);
  const others = names.slice(0, -1);
  return `Co dnes k večeři: ${others.length ? `${others.join(', ')}, nebo ${last}` : last}?`;
}

/**
 * `over` is the id of the planned dinner that one of them would replace, when there is any;
 * `answers` is what the offers went by, `meals` are their ids and `isSent` says that
 * somebody else is asked, too.
 */
export function keepAsked({ date, over = null, answers, meals, isSent }) {
  try {
    localStorage.setItem(KEY, JSON.stringify({ version: VERSION, date, over, answers, meals, isSent }));
  } catch {
    // Rather none than other ones.
    dropAsked();
  }
}

export function dropAsked() {
  try {
    localStorage.removeItem(KEY);
  } catch { /* nothing was stored */ }
}

/** What the answers may be. Anything else in the storage would only stand in the way. */
const ANSWERS = { who: /^(two|family)$/, time: /^\d{0,3}$/, home: /^(yes|no|use_up|new)$/ };

/** What was offered that day over the same planned dinner, or null. */
export function knownAsked(date, over = null) {
  try {
    const { version, date: day, over: planned, answers, meals, isSent } = JSON.parse(localStorage.getItem(KEY));
    const isGood = version === VERSION && day === date && planned === over
      && Object.entries(ANSWERS).every(([key, allowed]) => allowed.test(answers[key]))
      && meals.length >= 1 && meals.length <= 3 && meals.every(Number.isSafeInteger);
    return isGood ? { answers, meals, isSent: isSent === true } : null;
  } catch {
    return null;
  }
}
