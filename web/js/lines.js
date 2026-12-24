// The shopping list as the page shows it: what the server said last, with the
// changes it does not know yet, sorted into departments and the basket.

/** Lower case without diacritics. */
export const fold = (text) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();

const order = new Intl.Collator('cs', { numeric: true });

const wishIds = (line) => line.own.flatMap((wish) => wish.ids);
/** Are the two lines about the same thing? One written here has no key yet. */
export const isSame = (one, other) => (Boolean(one.key) && one.key === other.key)
  || wishIds(one).some((id) => wishIds(other).includes(id));

const place = (item) => (item.at_home ? 'home' : item.bought ? 'basket' : 'buy');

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

/** What the change of a line looks like when somebody ticks it. */
export const tickOf = (line, page) => ({
  kind: 'tick',
  week: page.monday,
  since: page.today,
  key: line.key,
  name: line.name,
  need: line.need,
  days: line.days,
  already: line.already,
  own: line.own.map(({ ids, amounts, text }) => ({ ids, amounts, text })),
});

/** "Mléko 2 l" without the amount, to be compared. */
const nameIn = (text) => fold(text.replace(/\s+\d.*$/, ''));

/** A line of something written here. What it is and how much, only the server can read. */
const written = (ids, text, page) => ({
  id: `own|${ids[0]}`, key: '', name: text, quantity: null,
  department: page.offered.find(({ name }) => fold(name) === nameIn(text))?.department ?? 'other',
  need: {}, days: [], meals: [], for_dinners: false, already: null, marks: [], at_home: false, bought: false,
  own: [{ ids, text, amounts: null }],
});

const isEmpty = (line) => !line.at_home && !line.bought && !line.own.length && !line.for_dinners;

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
    const line = same.find((other) => !other.bought);
    if (line) Object.assign(line, { id: `change|${id}`, bought: true, marks: [id] });
    // Both phones have it. It stays in the basket until both take it back.
    else if (same.length) same[0].marks = [...same[0].marks, id];
    // It left the list meanwhile. Somebody has it in the basket all the same.
    else if (isHere && shown) {
      lines.push({ ...shown, id: `change|${id}`, bought: true, marks: [id] });
    }
  },

  untick(lines, { id, change }, page) {
    for (const line of lines.filter((other) => other.bought && other.marks.some((mark) => change.marks.includes(mark)))) {
      if (change.week !== page.monday && line.for_dinners) continue;
      if (change.key && line.key !== change.key) continue;
      const others = line.marks.filter((mark) => !change.marks.includes(mark));
      if (others.length) {
        line.marks = others;
        continue;
      }
      const isAlone = !lines.some((other) => other !== line && !other.bought && !other.at_home && isSame(other, line));
      Object.assign(line, { id: isAlone ? `${line.key || wishIds(line)[0]}|buy` : `change|${id}`, bought: false, marks: [] });
    }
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
 * Sorts lines the way the page shows them. `held` are lines that were ticked a
 * moment ago, as they were before: they stay where they are until nobody's finger
 * is near.
 */
export function sorted(page, lines, held = []) {
  const buy = lines.filter((line) => !line.bought && !line.at_home);
  let basket = lines.filter((line) => line.bought);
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
    home: lines.filter((line) => line.at_home).sort(byName),
    left,
    bought,
  };
}

/** Lines that somebody else, or this phone, has just ticked. */
export const newlyBought = (before, now) => before.filter((line) => !line.bought && !line.at_home
  && now.some((other) => other.bought && isSame(other, line))
  && !now.some((other) => !other.bought && !other.at_home && isSame(other, line)));

/** Names added before that fit what is being typed, without those on the list. */
export function offers(page, lines, typed, most = 4) {
  const word = fold(divided(`${typed}\u2026`).at(-1)?.replace('\u2026', '') ?? '');
  const listed = new Set(lines.filter((line) => !line.bought && !line.at_home).map((line) => fold(line.name)));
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
    .map(({ name, quantity }) => ['-', name, quantity].filter(Boolean).join(' '))])
  .filter((part) => part.length > 1)
  .map((part) => part.join('\n'))
  .join('\n\n');
