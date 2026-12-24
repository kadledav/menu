// When nobody's finger is near. A list that changes under a finger makes people
// tap on something else than they meant.

/** A finger whose end was never told, because its row went away. */
const FORGOTTEN_MS = 5000;

/**
 * Watches touches of `element` and scrolling. `after(ms, run)` runs once there
 * was none for that long; a new call replaces the one before. `isNear(ms)`: was
 * there one in the last `ms`?
 */
export function calmOf(element) {
  let last = -Infinity;
  let isDown = false;
  let timer = 0;
  const now = () => performance.now();
  const touched = ({ type, touches }) => {
    last = now();
    if (touches) isDown = touches.length > 0;
    else if (type === 'pointerdown') isDown = false;
  };
  for (const type of ['touchstart', 'touchmove', 'touchend', 'touchcancel', 'pointerdown', 'keydown']) {
    element.addEventListener(type, touched, { passive: true });
  }
  const scrolled = () => {
    if (element.isConnected) last = now();
    else removeEventListener('scroll', scrolled);
  };
  addEventListener('scroll', scrolled, { passive: true });

  const left = (ms) => {
    const wait = isDown ? Math.max(ms, FORGOTTEN_MS) : ms;
    return last + wait - now();
  };
  const after = (ms, run) => {
    clearTimeout(timer);
    const wait = left(ms);
    if (wait <= 0) run();
    // Looks again soon while a finger is down: it may leave any time.
    else timer = setTimeout(() => after(ms, run), isDown ? 100 : wait);
  };
  return { after, isNear: (ms) => left(ms) > 0 };
}
