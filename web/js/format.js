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
export const dayMonth = part({ day: 'numeric', month: 'numeric' });

export function addDays(iso, days) {
  const date = parse(iso);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

/** Monday of the week with the day. */
export const mondayOf = (iso) => addDays(iso, -((parse(iso).getUTCDay() + 6) % 7));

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

/** "3 porce", "2,5 porce" */
export const portions = (count) => (Number.isInteger(count)
  ? plural(count, 'porce', 'porce', 'porcí')
  : `${count.toLocaleString('cs-CZ')} porce`);

/** "a, b, c" cut after `most` names: "a, b a 5 dalších". */
export function fewNames(names, most = 2) {
  const rest = names.length - most;
  if (rest <= 0) return names.join(', ');
  return `${names.slice(0, most).join(', ')} a\u00a0${plural(rest, 'další', 'další', 'dalších').replace(' ', '\u00a0')}`;
}

/** "na středu 30. 12." */
export const onDay = (iso) => `na ${weekday(iso).replace(/a$/, 'u').replace(/e$/, 'i')} ${dayMonth(iso)}`;

/** For how many dinners a food was bought and when is the last. */
export const boughtFor = (dinners, last) => (dinners > 1
  ? `na ${plural(dinners, 'večeři', 'večeře', 'večeří')} do ${dayMonth(last)}`
  : onDay(last));

export function lastEaten(days) {
  if (days === 1) return 'naposledy včera';
  return `naposledy před ${days} dny`;
}

/** A name as shown: a one-letter word does not end a line. Not for data. */
export const tied = (name) => name.replace(/(^|[\s(„])((?:[aikosuvz] +)+)/gi,
  (_, before, words) => before + words.replace(/ +/g, '\u00a0'));

export const minutes = (value) => value && `${value}\u00a0min`;
