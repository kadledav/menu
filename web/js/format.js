// Czech wording of dates, counts and people.

export const WHO = [['two', 'Dva'], ['family', 'Rodina'], ['nobody', 'Nevaříme']];
/** Those a meal can be picked for. */
export const EATERS = WHO.filter(([who]) => who !== 'nobody');
export const TIME_LIMITS = [['30', 'Do 30 min'], ['60', 'Do hodiny'], ['', 'Je to jedno']];

const FOR_WHOM = { two: 'pro dva', family: 'pro rodinu', nobody: 'nevaříme' };
export const forWhom = (who) => FOR_WHOM[who];

/** Days travel as "2026-12-23"; UTC keeps them from shifting. */
const parse = (iso) => new Date(`${iso}T00:00:00Z`);
const part = (options) => {
  const format = new Intl.DateTimeFormat('cs-CZ', { ...options, timeZone: 'UTC' });
  return (iso) => format.format(parse(iso));
};

export const weekday = part({ weekday: 'long' });
export const shortDay = part({ weekday: 'short' });
const inFigures = part({ day: 'numeric', month: 'numeric' });
/** "28. 12.", never broken between two lines. */
export const dayMonth = (iso) => inFigures(iso).replaceAll(' ', '\u00a0');

export function addDays(iso, days) {
  const date = parse(iso);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

/** Monday of the week with the day. */
export const mondayOf = (iso) => addDays(iso, -((parse(iso).getUTCDay() + 6) % 7));

/** From Monday to Friday. */
export const isWorkday = (iso) => ![0, 6].includes(parse(iso).getUTCDay());

/** Today by the clock of this phone, for when the server cannot say. */
export const todayHere = () => {
  const now = new Date();
  return new Date(now - now.getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
};

/** Picks the form for 1, for 2–4 and for the rest. */
export function plural(count, one, few, many) {
  if (count === 1) return `${count} ${one}`;
  return count >= 2 && count <= 4 ? `${count} ${few}` : `${count} ${many}`;
}

/** "3 ze 7", "1 z 5": as the number is read, "sedmi" and "pěti". */
export const outOf = (one, all) => `${one} ${/^([23467]|1[2-7]|[2-47]\d|6\d|1\d\d)$/.test(all) && all !== 15 ? 'ze' : 'z'}\u00a0${all}`;

/** "3 porce", "2,5 porce", never split between two lines. */
export const portions = (count) => (Number.isInteger(count)
  ? plural(count, 'porce', 'porce', 'porcí').replace(' ', '\u00a0')
  : `${count.toLocaleString('cs-CZ')}\u00a0porce`);

/** "na 1 porci", "na 3 porce" */
export const onPortions = (count) => `na\u00a0${count === 1 ? '1 porci' : portions(count)}`;

/**
 * What an offer says of the food for it: "Chybí: smetana, brokolice a 2 další", `most` of
 * them by name. Null when nothing is known.
 */
export function foodFor({ ingredients: all, missing = [] }, most = 3) {
  if (!all && !missing.length) return null;
  return missing.length ? `Chybí: ${fewNames(missing, most)}` : 'Všechno je doma';
}

/** "a, b, c" cut after `most` names: "a, b a 5 dalších". */
export function fewNames(names, most = 2) {
  const rest = names.length - most;
  // The last name is no longer than "a 1 další".
  if (rest <= 1) return names.join(', ');
  return `${names.slice(0, most).join(', ')} a\u00a0${plural(rest, 'další', 'další', 'dalších').replace(' ', '\u00a0')}`;
}

/** "středu", as after "na" and "naplánoval" */
const dayAsObject = (iso) => weekday(iso).replace(/a$/, 'u').replace(/e$/, 'i');

/** At the beginning of a sentence. */
export const capital = (text) => text.charAt(0).toUpperCase() + text.slice(1);

/** "na středu 30. 12." */
export const onDay = (iso) => `na ${dayAsObject(iso)} ${dayMonth(iso)}`;

/** "ze středy", of what is left from that day. */
export function fromDay(iso) {
  const day = weekday(iso);
  const name = day.replace(/a$/, 'y').replace(/tvrtek$/, 'tvrtka').replace(/ek$/, 'ku');
  return `${/^[sč]/.test(day) ? 'ze' : 'z'}\u00a0${name}`;
}

/** "i na středu", for a dish that is cooked for that evening, too. */
export const alsoOn = (iso) => `i\u00a0na\u00a0${dayAsObject(iso)}`;

/** "a, b a c" */
export const listed = (names) => [names.slice(0, -1).join(', '), ...names.slice(-1)].filter(Boolean).join(' a\u00a0');

/** "na pátek a sobotu"; with the dates when those are not of the next days. */
export function onDays(days, today) {
  const isNear = days.every((day) => day < addDays(today, 7));
  return `na\u00a0${isNear ? daysAsObject(days) : listed(days.map((day) => `${dayAsObject(day)} ${dayMonth(day)}`))}`;
}

/** "pátek, sobotu a neděli" */
export const daysAsObject = (days) => listed(days.map(dayAsObject));

/**
 * Food that a dinner would eat before other ones: "Pak chybí: rýže na\u00a0pátek
 * a\u00a0sobotu". Without a day for the planned one, which goes nobody knows where yet.
 */
export function foodTaken(takes = [], most = 2) {
  if (!takes.length) return null;
  const said = [...new Set(takes.map(({ name }) => name))].map((food) => {
    const days = takes.filter(({ name }) => name === food).map(({ date }) => date);
    return days.includes(null) ? food : `${food} na\u00a0${daysAsObject(days)}`;
  });
  return `Pak chybí: ${fewNames(said, most)}`;
}

/** For how many dinners a food was bought and when is the last. */
export const boughtFor = (dinners, last) => (dinners > 1
  ? `na ${plural(dinners, 'večeři', 'večeře', 'večeří')} do ${dayMonth(last)}`
  : onDay(last));

/** The same for food that nobody bought here: nobody knows how much of it there is. */
export const saidFor = (dinners) => `asi na ${plural(dinners, 'večeři', 'večeře', 'večeří')}`;

export function lastEaten(days) {
  if (days === 1) return 'naposledy včera';
  return `naposledy před ${days} dny`;
}

const UNIT = 'min(?:ut\\p{L}*)?|hod(?:in\\p{L}*)?|h|° ?C|°|stup\\p{L}*|%|g|dkg|dag|dek\\p{L}*|kg|ml|cl|dl|l|mm|cm|ks|kus\\p{L}*|PL|ČL'
  + '|lžic\\p{L}*|lžič\\p{L}*|hrn\\p{L}*|strouž\\p{L}*|plát\\p{L}*|porc\\p{L}*';
const NUMBER_AND_UNIT = new RegExp(`(\\d|[½¼¾]|(?<!\\p{L})(?:půl|čtvrt|čtvrtě|čtvrti)) +(?=(?:${UNIT})(?!\\p{L}))`, 'giu');

/**
 * A text as shown: a one-letter word does not end a line and a number stays with
 * its unit. Not for data.
 */
export const tied = (text) => text
  .replace(/(^|[\s(„])((?:[aikosuvz] +)+)/gi, (_, before, words) => before + words.replace(/ +/g, '\u00a0'))
  .replace(/(\d) +(?=\d\/\d|[½¼¾])/g, '$1\u00a0')
  .replace(NUMBER_AND_UNIT, '$1\u00a0');

export const minutes = (value) => value && `${value}\u00a0min`;
