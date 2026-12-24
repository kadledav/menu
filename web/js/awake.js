// The screen of a phone that lies on the kitchen counter stays on.

/**
 * Keeps it on until the returned `release` is called. Where that does not work
 * nothing is said: the phone then goes dark as it always does.
 */
export function stayAwake() {
  let lock = null;
  let isOver = false;
  let isAsking = false;
  const take = async () => {
    if (isOver || isAsking || document.hidden || (lock && !lock.released)) return;
    isAsking = true;
    try {
      lock = await navigator.wakeLock?.request('screen');
      if (isOver) await lock?.release();
    } catch { /* not allowed now, for example with a low battery */ } finally {
      isAsking = false;
    }
  };
  // The system lets the screen go dark whenever the page is not seen. Some
  // browsers want a tap before the first try.
  document.addEventListener('visibilitychange', take);
  document.addEventListener('click', take);
  take();
  return () => {
    isOver = true;
    document.removeEventListener('visibilitychange', take);
    document.removeEventListener('click', take);
    lock?.release().catch(() => {});
  };
}
