// Ways back from what was done on one screen. Several may be open, but two buttons
// "Vrátit" at once say nothing about which is which: only the last one is shown.

export function waysBack() {
  let open = [];
  /** Forgets those that were drawn over, and `other`. */
  const without = (other) => open.filter((button) => button !== other && button.isConnected);
  const show = () => open.forEach((button, index) => { button.hidden = index < open.length - 1; });
  return {
    /** A button of the action just done, before or after it is drawn. Returns it. */
    add(button) {
      open = [...without(button), button];
      show();
      return button;
    },
    /** It was used; the one before it is the last one again. */
    drop(button) {
      open = without(button);
      show();
    },
  };
}
