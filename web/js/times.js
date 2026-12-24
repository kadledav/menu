// Times named in a recipe, as people write them: "20 až 30 minut", "2 a půl hodiny",
// "hodinu a čtvrt".

const HOUR = 60;
/** What takes longer is not waited for in the kitchen. */
const MOST_MINUTES = 4 * 60;

/** Numbers in words, in the forms that stand before "minut" and "hodin". */
const valuesOf = (rows, first, by) => new Map(rows.flatMap((row, index) => row.split(' ').map((word) => [word, first + by * index])));
const ONES = valuesOf([
  'jedna jednu jedné jeden', 'dva dvě dvou', 'tři tří třech', 'čtyři čtyř čtyřech', 'pět pěti', 'šest šesti', 'sedm sedmi',
  'osm osmi', 'devět devíti',
], 1, 1);
const TEENS = valuesOf([
  'deset deseti', 'jedenáct', 'dvanáct', 'třináct', 'čtrnáct', 'patnáct', 'šestnáct', 'sedmnáct', 'osmnáct', 'devatenáct',
], 10, 1);
const TENS = valuesOf(['dvacet', 'třicet', 'čtyřicet', 'padesát', 'šedesát', 'sedmdesát', 'osmdesát', 'devadesát'], 20, 10);
const PARTS = new Map([
  ['půl', 1 / 2], ['čtvrt', 1 / 4], ['½', 1 / 2], ['¼', 1 / 4], ['¾', 3 / 4], ['⅓', 1 / 3], ['⅔', 2 / 3],
  ...['tři', 'tří', 'tři ', '3 '].flatMap((three) => ['čtvrtě', 'čtvrti', 'čtvrtiny'].map((word) => [three + word, 3 / 4])),
]);

const oneOf = (words) => [...words].sort((a, b) => b.length - a.length).join('|').replaceAll(' ', '\\s+');
/** Less than one: "půl", "3/4". */
const PART = `(?:[1-3]\\s?/\\s?[2-4]|${oneOf(PARTS.keys())})`;
/** "pět", "patnácti", "dvacet pět", "pětadvacet" */
const IN_WORDS = `(?:(?:jedn|${oneOf(ONES.keys())})a)?(?:${oneOf(TENS.keys())})i?(?:\\s+(?:${oneOf(ONES.keys())})(?!\\p{L}))?`
  + `|(?:${oneOf(TEENS.keys())})i?|${oneOf(ONES.keys())}`;
const WHOLE = `(?:\\d+(?:-?ti)?|${IN_WORDS})`;
/** "20", "1,5", "1:30", "2 a půl", "1 1/2", "1½". The longest goes first. */
const COUNT = `(?:\\d+[.,:]\\d+|${WHOLE}(?:\\s+a\\s+|\\s*)${PART}|${PART}|${WHOLE})`;
const MINUTES = 'min(?:ut(?:a|y|u|ě|ách|ám|ami|ek|k[auyo]|ce)?)?';
const HOURS = 'h(?:od(?:in(?:a|y|u|ě|ách|ám|ami|ek|k[auyo]|ce)?)?)?';
/** An hour without a number, or with one grown together with it. */
const ALONE = '(?:půl|čtvrt|tř[ií]\\s?čtvrtě)hodin(?:a|u|y|ku|ka|ky)|hodin(?:a|u|ku|ka)|minut(?:u|ku)';
/** Of what somebody measures, not of an hour: "hodinu a půl litru vody". */
const OTHER = '(?:k(?:g|il|ost)|d(?:kg|ek|l|áv)|g|ml|l|lit|hrn|lž|množ|bal|ks|cibul|citr)';
const END = '(?![\\p{L}\\d])';
/** "a půl", "a 20 minut", "30 min" */
const MORE = `\\s+a\\s+${PART}${END}(?!\\s*${OTHER})|\\s*(?:a\\s+)?${WHOLE}\\s*${MINUTES}${END}`;
/** What may follow after hours: more of them, also after the dot of "hod.", or just "30" of "1h30". */
const REST = `(?:(?<=\\P{L}h(?:od)?)\\.)?(?:${MORE})|\\s?[0-5]\\d(?!\\s*[\\p{L}\\d°%/:]|[.,]\\d)`;
const TIME = `(?:(?:${COUNT}\\s*${HOURS}(?!\\p{L})|(?:${ALONE})${END})(?:${REST})?|${COUNT}\\s*${MINUTES}${END})`;
const TO = '\\.?\\s*(?:-|–|—|až|nebo|či|do)\\s*';
const TIMES = new RegExp(
  `(?<![\\p{L}\\d½¼¾⅓⅔])(?:(?<low>${COUNT})${TO}(?<high>${TIME})|(?<first>${TIME})(?:${TO}(?<last>${TIME})|\\s+(?:až|či)\\s+(?<more>${COUNT})${END})?)`, 'giu');
const SPLIT = new RegExp(
  `^(?:(?<count>${COUNT})\\s*(?:(?<minutes>${MINUTES})|(?<hours>${HOURS}))|(?<alone>${ALONE}))(?<rest>\\P{L}.*)?$`, 'iu');

/** A number that is a part of something else: a fraction nobody writes, a sum, the end of "sto dvacet". */
const TORN = /(?:[\d½¼¾]\s*[.,:/+]|\d\s*(?:-|–|—|až|nebo|či|a)|(?<!\p{L})st[oaě])\s*$/iu;
/** "každých 10 minut zamíchejte" is nothing to wait for the end of, "v 1 hodinu" is a time of the day. */
const NO_WAIT = /(?<!\p{L})(?:každ\p{L}*|co|(?:\p{L}*krát|jednou|\d+\s?[x×])\s+za|ve?|o|poslední\p{L}*)\s+(?:(?:asi|cca|zhruba|přibližně)\.?\s+)?$/iu;
/** "10 minut před koncem" is counted from the other side, and seconds are too short to be left out. */
const NOT_THIS = /^\.?\s*(?:před(?:em|tím)?(?!\p{L})|(?:a\s+)?[\d½]+\s*(?:s|sek\p{L}*|vt\p{L}*)(?!\p{L}))/iu;

const plain = (text) => text.toLowerCase().replace(/\s+/g, ' ').trim();

function inWords(text) {
  const known = ONES.get(text) ?? TEENS.get(text) ?? TEENS.get(text.replace(/i$/, ''));
  if (known) return known;
  const [, before, ten, after] = text.match(new RegExp(`^(?:(\\p{L}+)a)?(${oneOf(TENS.keys())})i?(?: (\\p{L}+))?$`, 'u')) ?? [];
  const one = before === 'jedn' ? 1 : ONES.get(before ?? after);
  return TENS.get(ten) + (before || after ? one : 0);
}

/** The value of a COUNT, or NaN when it is not clear. */
function numberOf(text) {
  const count = plain(text);
  if (PARTS.has(count)) return PARTS.get(count);
  const [, units, sign, digits] = count.match(/^(\d+)([.,:])(\d+)$/) ?? [];
  if (sign === ':') return digits.length === 2 && digits < 60 ? Number(units) + digits / 60 : NaN;
  // "1.30 hod" may be an hour and a half as well.
  if (sign) return digits.length === 1 || /^(?:25|50|75)$/.test(digits) ? Number(`${units}.${digits}`) : NaN;
  const [, above, below] = count.match(/^(\d)\s?\/\s?(\d)$/) ?? [];
  if (above) return above < below ? above / below : NaN;
  if (/^\d+(?:-?ti)?$/.test(count)) return parseInt(count, 10);
  const mixed = count.match(new RegExp(`^(${WHOLE})(?: a |\\s*)(${PART})$`, 'iu'));
  return mixed ? numberOf(mixed[1]) + numberOf(mixed[2]) : inWords(count);
}

/** Minutes of a TIME, or NaN. */
function minutesOf(text) {
  const { count, hours, alone, rest } = text.match(SPLIT).groups;
  if (alone) {
    const [, part] = alone.match(/^(.*?)(?:hodin|minut)/i);
    return (part ? numberOf(part) : 1) * (/minut/i.test(alone) ? 1 : HOUR) + restOf(rest);
  }
  return numberOf(count) * (hours ? HOUR : 1) + restOf(rest);
}

function restOf(text = '') {
  const rest = plain(text).replace(/^\.?\s*(?:a )?/, '');
  if (!rest) return 0;
  const isMinutes = /min|^\d\d$/.test(rest);
  return numberOf(rest.replace(/\s*min.*$/, '')) * (isMinutes ? 1 : HOUR);
}

/**
 * Minutes named in a step, each once. Of "15–20 minut" it is the lower number:
 * it is better to look too early than too late. What is not clear is left out:
 * a wrong time is worse than none.
 */
export function minutesIn(step) {
  const found = new Set();
  for (const { 0: all, groups, index } of step.matchAll(TIMES)) {
    const before = step.slice(0, index);
    if (TORN.test(before) || NO_WAIT.test(before) || NOT_THIS.test(step.slice(index + all.length))) continue;
    const { low, high, first, last, more } = groups;
    // "20 až 30 minut", "hodinu až dvě": the other number has no unit of its own.
    const unit = (time) => (/^minut/i.test(time) || time.match(SPLIT).groups.minutes ? 1 : HOUR);
    const from = low ? numberOf(low) * unit(high) : minutesOf(first);
    const to = high || last ? minutesOf(high ?? last) : more ? numberOf(more) * unit(first) : Infinity;
    // One that goes down is no range.
    const minutes = from < to ? from : NaN;
    const whole = Math.round(minutes);
    if (Math.abs(minutes - whole) < 0.01 && whole >= 1 && whole <= MOST_MINUTES) found.add(whole);
  }
  return [...found];
}
