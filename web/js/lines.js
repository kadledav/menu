// The shopping list as the page shows it: what the server said last, with the
// changes it does not know yet, sorted into departments and the basket.

import { toBuy } from './bunches.js';

/** Lower case without diacritics. */
export const fold = (text) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();

const order = new Intl.Collator('cs', { numeric: true });

const wishIds = (line) => line.own.flatMap((wish) => wish.ids);
/** Are the two lines about the same thing? One written here has no key yet. */
export const isSame = (one, other) => (Boolean(one.key) && one.key === other.key)
  || wishIds(one).some((id) => wishIds(other).includes(id));

const isToBuy = (line) => !line.bought && !line.at_home;
/** Somebody has it in the basket. What they `had` at home is ticked too, but not there. */
export const isInBasket = (line) => line.bought && !line.had;

const idToBuy = (line) => `${line.key || wishIds(line)[0]}|buy`;
const place = (item) => (item.at_home ? 'home' : isToBuy(item) ? 'buy' : item.had ? 'had' : 'basket');

/**
 * "mléko 1,5 l, chleba" as two things: a comma inside a number divides nothing,
 * and neither does one in brackets.
 */
export const divided = (text) => text.split(/(?:[;\n]|,(?!\d)|(?<!\d),)(?![^(\n]*\))/)
  .map((part) => part.trim().replace(/\s+/g, ' '))
  .filter(Boolean);

/** The server takes no longer ones, `PANTRY_NAME_CHARS`. */
const MOST_CHARS = 80;
export const isTooLong = (thing) => [...thing].length > MOST_CHARS;

const wishesOf = (line) => line.own.map(({ ids, amounts, text }) => ({ ids, amounts, text }));

/** What the change of a line looks like when somebody ticks it. */
export const tickOf = (line, page) => ({
  kind: 'tick',
  week: page.monday,
  since: page.today,
  // What was put away since then the server does not count twice.
  stamp: page.stamp,
  key: line.key,
  name: line.name,
  need: line.need,
  days: line.days,
  already: line.already,
  own: wishesOf(line),
});

/** They have it at home, this time only: for these meals, not for others that come to their days. */
export const hadOf = (line, page) => ({ ...tickOf(line, page), meals: line.meals, had: true });

/** They always have it at home. */
export const alwaysOf = (line) => ({ kind: 'always', key: line.key, name: line.name, own: wishesOf(line) });

/** What is at home by the list has to be bought. */
export const buyOf = (line, page) => ({ kind: 'buy', key: line.key, stamp: page.stamp });

/** What they once said they have is there still: for the dinners of the line. */
export const stillOf = (line) => ({ kind: 'still', key: line.key, name: line.name, days: line.days });

/** What of the basket goes home: the food for dinners, and the ids of what was added by hand. */
export const putAwayOf = (lines) => {
  const bought = lines.filter(isInBasket);
  return {
    keys: bought.filter((line) => line.for_dinners).map((line) => line.key),
    own: bought.flatMap(wishIds),
  };
};

/** "Mléko 2 l" without the amount, to be compared. */
const nameIn = (text) => fold(text.replace(/\s+\d.*$/, ''));

/** A line of something written here. What it is and how much, only the server can read. */
const written = (ids, text, page) => ({
  id: `own|${ids[0]}`, key: '', name: text, quantity: null,
  department: page.offered.find(({ name }) => fold(name) === nameIn(text))?.department ?? 'other',
  need: {}, days: [], meals: [], for_dinners: false, already: null, marks: [], at_home: false, bought: false,
  own: [{ ids, text, amounts: null }],
});

const isEmpty = (line) => isToBuy(line) && !line.own.length && !line.for_dinners;

/** Splits off the part of a line that was bought for tonight; the rest stays. */
const partOf = (line, shown, id) => {
  const part = {
    ...line, id: `change|${id}`, need: shown.need, days: shown.days, meals: shown.meals, quantity: shown.quantity,
    for_dinners: shown.for_dinners, own: line.own, tonight: null,
  };
  Object.assign(line, {
    quantity: line.tonight.rest.quantity, own: [], tonight: null,
    already: shown.for_dinners ? { marks: [id], amounts: shown.need, dinners: shown.days.length } : line.already,
  });
  return part;
};

/** All of a line that is to be bought again, when something of it is for today. */
const wholeTonight = ({ need, days, meals, quantity }, page) => (days.includes(page.today)
  ? { need, days, meals, quantity, rest: null } : null);

/** A line at home as one to buy, together with what of it was to be bought already. */
const together = (home, rest, page) => {
  const need = { ...home.need };
  for (const [unit, amount] of Object.entries(rest?.need ?? {})) need[unit] = (need[unit] ?? 0) + amount;
  const line = {
    ...home,
    ...rest,
    need,
    days: [...new Set([...home.days, ...rest?.days ?? []])].sort(),
    meals: [...new Set([...home.meals, ...rest?.meals ?? []])],
    // The server adds them up; until then both are said.
    quantity: [home.quantity, rest?.quantity].filter(Boolean).join(' + ') || null,
    at_home: false,
    maybe_home: false,
    // What is bought again may be for a dinner of the next days.
    too_early_for: [],
  };
  return { ...line, id: idToBuy(line), tonight: wholeTonight(line, page) };
};

const MAKE = {
  add(lines, { id, change }, page) {
    lines.push(written([id], change.text, page));
  },

  edit(lines, { change }, page) {
    const isIt = (wish) => wish.ids.some((id) => change.ids.includes(id));
    const line = lines.find((other) => !other.bought && other.own.some(isIt));
    if (!line) return lines;
    const before = line.own.find(isIt);
    if (nameIn(before.text) !== nameIn(change.text)) {
      // Another thing has nothing to do with the line any more.
      line.own = line.own.filter((wish) => !isIt(wish));
      return [...lines.filter((other) => !isEmpty(other)), written(before.ids, change.text, page)];
    }
    line.own = line.own.map((wish) => (isIt(wish) ? { ...wish, text: change.text, amounts: null } : wish));
    if (!line.for_dinners && line.own.length === 1) Object.assign(line, { name: change.text, quantity: null });
    return lines;
  },

  remove(lines, { change }) {
    for (const line of lines.filter((other) => !other.bought)) {
      line.own = line.own.filter((wish) => !wish.ids.some((id) => change.ids.includes(id)));
    }
    return lines.filter((line) => !isEmpty(line));
  },

  tick(lines, { id, change, shown }, page) {
    const bought = { ...change, own: change.own ?? [] };
    // What is bought for the dinners of one week does not matter in another one.
    const isHere = change.week === page.monday;
    const same = lines.filter((other) => !other.at_home && isSame(other, bought)
      && (isHere || (!other.for_dinners && bought.own.length)));
    const ticked = { id: `change|${id}`, bought: true, had: Boolean(change.had), marks: [id] };
    const line = same.find(isToBuy);
    const basket = same.find(isInBasket);
    if (change.had) {
      if (!line) return lines;
      // What was only added by hand is of no interest any more.
      if (!line.for_dinners) return lines.filter((other) => other !== line);
      Object.assign(line, ticked, { own: [] });
    } else if (line) {
      if (shown?.isPart && line.tonight?.rest) lines.push(Object.assign(partOf(line, shown, id), ticked));
      else Object.assign(line, ticked);
    }
    // Both phones have it. It stays in the basket until both take it back.
    else if (basket) basket.marks = [...basket.marks, id];
    else if (same.length) Object.assign(same[0], ticked);
    // It left the list meanwhile. Somebody has it in the basket all the same.
    else if (isHere && shown) lines.push({ ...shown, ...ticked });
    return lines;
  },

  always(lines, { id, change }) {
    const isIt = (line) => isToBuy(line) && isSame(line, change);
    const [line] = lines.filter(isIt);
    if (!line) return lines;
    Object.assign(line, { id: `change|${id}`, at_home: true, marks: [id], own: [], quantity: null });
    return lines;
  },

  buy(lines, { change }, page) {
    const home = lines.find((line) => line.at_home && line.key === change.key);
    if (!home) return lines;
    const rest = lines.find((line) => isToBuy(line) && line.key === change.key);
    return [...lines.filter((line) => line !== home && line !== rest), together(home, rest, page)];
  },

  still(lines, { id, change }) {
    const line = lines.find((other) => isToBuy(other) && other.key === change.key);
    if (line) Object.assign(line, { id: `change|${id}`, at_home: true, marks: [id] });
    return lines;
  },

  /**
   * `shown` is what a line was before they said that they have it at home, or that it
   * has to be bought: then with what of it was to be bought before, `rest`.
   */
  untick(lines, { id, change, shown }, page) {
    if (shown?.isHome) {
      const { rest, isHome, ...home } = shown;
      const line = lines.find((other) => isToBuy(other) && other.key === home.key);
      // Somebody bought it meanwhile.
      if (!line) return lines;
      return [...lines.filter((other) => other !== line), home, ...rest ? [rest] : []];
    }
    const isTaken = (line) => (line.bought || line.at_home) && line.marks.some((mark) => change.marks.includes(mark));
    const isShared = (line) => isTaken(line) && line.marks.some((mark) => !change.marks.includes(mark));
    if (shown && !lines.some(isShared)) {
      const rest = lines.filter((line) => !isTaken(line) && !(shown.isAlways && line.at_home && isSame(line, shown)));
      return rest.some((line) => isToBuy(line) && isSame(line, shown)) ? rest : [...rest, { ...shown, id: idToBuy(shown) }];
    }
    for (const line of lines.filter(isTaken)) {
      if (change.week !== page.monday && line.for_dinners) continue;
      if (change.key && line.key !== change.key) continue;
      const others = line.marks.filter((mark) => !change.marks.includes(mark));
      if (others.length) {
        line.marks = others;
        continue;
      }
      const rest = lines.find((other) => other !== line && isToBuy(other) && isSame(other, line));
      if (line.for_dinners && rest?.already) {
        // It was only a part of what the dinners need, and it is one again.
        const { amounts, dinners } = rest.already;
        Object.assign(line, { need: amounts, days: line.days.slice(0, dinners) });
      }
      Object.assign(line, {
        id: rest ? `change|${id}` : idToBuy(line),
        at_home: false, bought: false, had: false, marks: [], tonight: line.tonight ?? wholeTonight(line, page),
      });
    }
    return lines;
  },

  place(lines, { change }) {
    for (const line of lines) {
      if (change.key ? line.key === change.key : wishIds(line).includes(change.own)) line.department = change.department;
    }
  },
};

/** The lines of a page with the changes made since, `entries` of the queue. */
export function linesOf(page, entries) {
  let lines = page.items.map((item) => ({ ...item, id: `${item.key || wishIds(item)[0]}|${place(item)}` }));
  for (const entry of entries) lines = MAKE[entry.change.kind]?.(lines, entry, page) ?? lines;
  return lines;
}

/**
 * The same lines for a shopping for tonight only. A line to buy shows the part for
 * today; ticking it leaves the rest for another day. What was added by hand has no
 * day and somebody wants it, so it is always there.
 */
export function onlyTonight(lines) {
  return lines.flatMap((line) => {
    const { tonight } = line;
    const isTonight = tonight?.days.length > 0;
    if (!isToBuy(line) || ((isTonight || line.own.length) && !(line.for_dinners && tonight?.rest))) return [line];
    if (!isTonight && !line.own.length) return [];
    const { need, days, meals, quantity } = tonight;
    return [{ ...line, need, days, meals, quantity, for_dinners: isTonight, already: null, too_early_for: [], isPart: true }];
  });
}

/** How many lines the dinners still need. What was added by hand is on every list. */
export const leftForDinners = (lines) => lines.filter((line) => isToBuy(line) && line.for_dinners).length;

/** How many lines have something to buy for tonight's dinner, and for other days. */
export function daysOf(lines) {
  const buy = lines.filter(isToBuy);
  const tonight = buy.filter((line) => line.tonight?.days.length);
  const later = buy.filter((line) => line.for_dinners && (line.tonight?.rest || !line.tonight?.days.length));
  return { tonight: tonight.length, later: later.length };
}

/**
 * Sorts lines the way the page shows them. `held` are lines that were ticked a
 * moment ago, as they were before: they stay where they are until nobody's finger
 * is near.
 */
export function sorted(page, lines, held = []) {
  const buy = lines.filter(isToBuy);
  let basket = lines.filter(isInBasket);
  const left = buy.length;
  const bought = basket.length;
  const rows = [...buy];
  for (const line of held) {
    const now = basket.find((other) => isSame(other, line));
    if (!now || buy.some((other) => isSame(other, line))) continue;
    basket = basket.filter((other) => other !== now);
    rows.push({ ...now, id: line.id, name: line.name, quantity: line.quantity, department: line.department });
  }
  const byName = (one, other) => order.compare(one.name, other.name);
  const known = new Set(page.departments.map(({ code }) => code));
  const departmentOf = (line) => (known.has(line.department) ? line.department : 'other');
  return {
    departments: page.departments
      .map(({ code, title }) => ({
        code, title, lines: rows.filter((line) => departmentOf(line) === code).sort(byName),
      }))
      .filter((department) => department.lines.length),
    basket: basket.sort(byName),
    home: lines.filter((line) => line.at_home || line.had).sort(byName),
    left,
    bought,
  };
}

/** Lines that somebody else, or this phone, has just ticked. */
export const newlyBought = (before, now) => before.filter((line) => isToBuy(line)
  && now.some((other) => isInBasket(other) && isSame(other, line))
  && !now.some((other) => isToBuy(other) && isSame(other, line)));

/** Names added before that fit what is being typed, without those on the list. */
export function offers(page, lines, typed, most = 4) {
  const word = fold(divided(`${typed}\u2026`).at(-1)?.replace('\u2026', '') ?? '');
  const listed = new Set(lines.filter(isToBuy).map((line) => fold(line.name)));
  return page.offered
    .map(({ name }) => name)
    .filter((name) => !listed.has(fold(name)) && fold(name) !== word)
    .filter((name) => fold(name).split(' ').some((part) => part.startsWith(word)) || fold(name).startsWith(word))
    .slice(0, most);
}

/** The text with the last thing in it replaced by a name that was offered. */
export const completed = (typed, name) => {
  const start = divided(`${typed}\u2026`).slice(0, -1);
  return [...start, name].join(', ');
};

/** What is left to be bought, to be sent as a message. */
export const asText = ({ departments }) => departments
  .map(({ title, lines }) => [title, ...lines.filter((line) => !line.bought)
    .map((line) => ['-', line.name, toBuy(line)].filter(Boolean).join(' '))])
  .filter((part) => part.length > 1)
  .map((part) => part.join('\n'))
  .join('\n\n');
