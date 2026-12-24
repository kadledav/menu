// Ways back from what was done on one screen. Several may be open, but two buttons
// "Vrátit" at once say nothing about which is which: only the last one is shown.

/**
 * `screen` is the element they are drawn in. It may not be on the page yet: a screen is
 * drawn first and shown then.
 */
export function waysBack(screen) {
  let open = [];
  /** One that is drawn over does not count. It may be drawn again, see `drawn`. */
  const show = (last = open.findLast((button) => screen.contains(button))) =>
    open.forEach((button) => { button.hidden = button !== last; });
  return {
    /** A button of the action just done, before or after it is drawn. Returns it. */
    add(button) {
      open = [...open.filter((other) => other !== button), button];
      show(button);
      return button;
    },
    /** It was used; the one before it is the last one again. */
    drop(button) {
      open = open.filter((other) => other !== button);
      show();
    },
    /** To be called when the screen is drawn again, with some of them or without. */
    drawn: () => show(),
  };
}
