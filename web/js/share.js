// Sending a text to somebody: the sheet of the phone, or the clipboard where there is none.

import { notice } from './dom.js';

/** `copied` and `failed` are what to say when it was only copied, or did not work. */
export async function share(text, { copied, failed }) {
  try {
    if (navigator.share) await navigator.share({ text });
    else {
      await navigator.clipboard.writeText(text);
      notice(copied);
    }
  } catch (error) {
    // Closed without sending is all right.
    if (error.name !== 'AbortError') notice(failed);
  }
}
