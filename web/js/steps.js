// A recipe as somebody wrote it, taken apart into steps for cooking.

/** A line up to this long is one step, as it was written. */
const LONG_LINE = 200;
/** Sentences of a longer one go together up to so many letters. */
const LONG_STEP = 140;

/**
 * What makes "krok 1" a number of the step: the end of the line, or a mark before the
 * text. "Krok 3 zopakujte" and "Krok 1–3 opakujte" speak of other steps.
 */
const MARK = '\\s*(?:$|[.):–-]\\s*(?=[\\p{L}„"(]|$)|[.):]\\s+(?=\\d)|[–-]\\s+(?=\\d{3}))';
/** "Krok 1:", "1. krok:", "1." and "1)", also right before the word, but not "1.5 l". */
const NUMBER = new RegExp(`^(?:krok\\s*\\d+${MARK}|\\d+\\s*\\.\\s*krok${MARK}|\\d+\\s*[.):]\\s*(?=\\p{L}|$))`, 'iu');
const BULLET = /^[-•*–]\s*/;
/** A dot after these does not end a sentence. */
const SHORT = /(?:^|\s)(?:např|tj|tzv|tzn|popř|příp|resp|atd|cca|asi|č|hl|vel|lž|pol|ks)\.$/i;

/** "1. Uvařte. 2. Sceďte." on one line; the numbers have to go one by one. */
function numbered(line) {
  const parts = line.split(/\s+(?=\d+[.)]\s*\p{Lu})/u);
  const isInOrder = parts.length > 1 && parts.every((part, index) => part.startsWith(String(index + 1)));
  return isInOrder ? parts : [line];
}

function sentences(line) {
  const all = [];
  for (const part of line.split(/(?<=[.!?])\s+(?=[\p{Lu}„(])/u)) {
    if (all.length && SHORT.test(all.at(-1))) all.push(`${all.pop()} ${part}`);
    else all.push(part);
  }
  return all;
}

function shortened(line) {
  if (line.length <= LONG_LINE) return [line];
  const steps = [];
  for (const sentence of sentences(line)) {
    if (steps.length && steps.at(-1).length + sentence.length < LONG_STEP) steps.push(`${steps.pop()} ${sentence}`);
    else steps.push(sentence);
  }
  return steps;
}

/** The steps of a recipe, without their numbers. */
export function stepsOf(text) {
  const lines = (text ?? '').split(/\n+/).flatMap((line) => numbered(line.trim()))
    .map((line) => line.replace(BULLET, '').replace(NUMBER, '').trim())
    .filter(Boolean);
  const steps = [];
  // "Omáčka:" is no step, it belongs to the next one.
  let title = '';
  for (const line of lines) {
    if (/^[^.]{1,40}:$/.test(line)) {
      title = title ? `${title} ${line}` : line;
      continue;
    }
    steps.push(...shortened(title ? `${title} ${line}` : line));
    title = '';
  }
  return title ? [...steps, title] : steps;
}
