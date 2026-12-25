// The question about tonight for somebody who has the other phone, and whether the server
// knows that it was sent. The phone may close the app behind the messages, or be without a
// connection just then, so that is kept until the server hears of it.

const KEY = 'menu-asked';
/** Changes with the shape of what is stored; another one is thrown away. */
const VERSION = 2;

/** "Co dnes k večeři: Guláš, Kari, nebo Pizza?" */
export function asking(names) {
  const last = names.at(-1);
  const others = names.slice(0, -1);
  return `Co dnes k večeři: ${others.length ? `${others.join(', ')}, nebo ${last}` : last}?`;
}

/** `number` is of the dinners that were sent that day. */
export function keepSent(date, number) {
  try {
    localStorage.setItem(KEY, JSON.stringify({ version: VERSION, date, number }));
  } catch { /* the server most likely hears of it now */ }
}

export function dropSent() {
  try {
    localStorage.removeItem(KEY);
  } catch { /* nothing was stored */ }
}

/** The number of what was sent that day and the server does not know of, or null. */
export function untoldSent(date) {
  try {
    const { version, date: day, number } = JSON.parse(localStorage.getItem(KEY));
    return version === VERSION && day === date && Number.isSafeInteger(number) ? number : null;
  } catch {
    return null;
  }
}
