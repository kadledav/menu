import { ApiError, Unreachable } from '../api.js';
import { toBuy } from '../bunches.js';
import { calmOf } from '../calm.js';
import { choices, folded, h, icon, keptRows, notice } from '../dom.js';
import { addDays, dayMonth, onDays, plural, tied, todayHere } from '../format.js';
import {
  alwaysOf, asText, buyOf, daysOf, hadOf, isInBasket, isSame, leftForDinners, linesOf, newlyBought, onlyTonight,
  putAwayOf, sorted, stillOf, tickOf,
} from '../lines.js';
import { sliding } from '../refresh.js';
import { share as sendText } from '../share.js';
import { shop } from '../shop.js';
import { statusText } from '../status.js';
import { addingForm } from './adding.js';
import { openLine } from './line.js';
import { staplesCard } from './staples.js';
import { undoBar } from './undo.js';
import { weekHeader } from './week.js';

/** How long the last known list waits for a fresh one before it is shown. */
const PATIENCE_MS = 700;
/** What was ticked stays in its place until the finger is gone for this long. */
const HELD_MS = 1500;
/** News from the other phone wait for this long after a tap. */
const CALM_MS = 800;
/** A tap on a row so soon after it moved was meant for another one. */
const MOVED_MS = 250;
/** A second tap on the same row this soon is a mistake. */
const DOUBLE_MS = 350;
/** How long the line under the field says what was added. */
const SAID_MS = 2500;

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function shopping(_, asked) {
  let page = null;
  let lines = [];
  /** The same as they are on the screen: all of them, or what is for tonight. */
  let visible = [];
  let isTonight = false;
  let shown = null;
  /** Lines ticked a moment ago, as they were. */
  let held = [];
  let moved = { rows: new Set(), at: -Infinity };
  let last = { id: null, at: -Infinity };
  /** Monday of the week on the screen. */
  let drawn = null;

  const isMistake = (id, { target }) => {
    const now = performance.now();
    const isDouble = last.id === id && now - last.at < DOUBLE_MS;
    const isMoved = now - moved.at < MOVED_MS && moved.rows.has(target.closest('li'));
    if (!isMoved) last = { id, at: now };
    return isDouble || isMoved;
  };

  // ── rows ────────────────────────────────────────────────────────────────

  /** Fresh meat or fish for a dinner that is too far for it. */
  const tooEarly = ({ too_early_for: days, bought, own }) => !bought && !own.length && days?.length > 0
    && h('small', { class: 'later' }, `${onDays(days, page.today)}, kupte později nebo zamražte`);
  const boxRow = (line, extra) => h('li', { class: line.bought && 'bought' },
    h('label', { class: 'check' },
      h('input', { type: 'checkbox', checked: line.bought, 'data-focus': line.id, onchange: (event) => toggle(line, event) }),
      h('span', { class: 'thing' }, tied(line.name)),
      h('span', { class: 'quantity' }, toBuy(line) ?? ''), tooEarly(line)),
    extra);
  const row = (line) => boxRow(line, [
    // What somebody wrote to it has to be bought in any case.
    line.maybe_home && !line.bought && !line.own.length && h('button', {
      type: 'button', class: 'chip', 'aria-label': `${line.name}: ještě je doma`,
      onclick: (event) => !isMistake(`still ${line.id}`, event) && still(line),
    }, 'Ještě je'),
    h('button', {
      type: 'button', class: 'icon-button', 'aria-label': `Víc o\u00a0položce ${line.name}`,
      onclick: (event) => !isMistake(`more ${line.id}`, event)
        && openLine(lines.find(({ id }) => id === line.id) ?? line, page.departments, { change, have }),
    }, icon('more')),
  ]);

  const toggle = (line, event) => {
    if (isMistake(line.id, event)) {
      event.target.checked = line.bought;
      return;
    }
    if (line.bought) untick(line, line.marks);
    else tick(line);
  };
  const tick = (line) => {
    const id = change(tickOf(line, page), line);
    if (id) undo.show(`V košíku: ${tied(line.name)}`, { line, marks: [id] });
  };
  const have = (line, isAlways) => {
    const id = change(isAlways ? alwaysOf(line) : hadOf(line, page), line);
    if (!id) return;
    const text = `${isAlways ? 'Máme vždycky' : 'Tentokrát máme'}: ${tied(line.name)}`;
    undo.show(text, { line, marks: [id], before: { ...line, isAlways } });
  };
  const still = (line) => {
    const id = change(stillOf(line), line);
    if (id) undo.show(`Ještě je doma: ${tied(line.name)}`, { line, marks: [id], before: { ...line, isAlways: true } });
  };
  /** It ran out, whatever the list thinks. */
  const buy = (line) => {
    const rest = lines.find((other) => !other.at_home && !other.bought && isSame(other, line));
    const id = change(buyOf(line, page), line);
    if (id) undo.show(`Koupit: ${tied(line.name)}`, { line, marks: [id], before: { ...line, rest, isHome: true } });
  };
  /** `before` is the line as it was before they said that they have it, or have not. */
  const untick = (line, marks, before) => {
    undo.hide();
    change({ kind: 'untick', week: page.monday, key: line.key, marks }, before);
  };
  const undo = undoBar(({ line, marks, before, week: untidy }) => {
    if (untidy) {
      tidied.delete(untidy);
      refresh();
    } else untick(line, marks, before);
  });

  /** Weeks whose baskets go home once nobody can take it back. */
  const tidied = new Set();
  const tidy = (week) => {
    tidied.add(week);
    undo.show(`Uklizeno: nákup od ${dayMonth(week)}`, { week }, async () => {
      try {
        await shop.tidy(week);
      } catch (error) {
        if (!(error instanceof Unreachable)) throw error;
        notice('Teď není spojení. Košík na vás počká.');
      } finally {
        tidied.delete(week);
        refresh();
      }
    });
    refresh();
  };

  /** Makes a change, shows it at once and lets the server know. */
  const change = (what, line) => {
    shop.stay(page.monday);
    const id = shop.change(what, line);
    refresh();
    shop.sync();
    return id;
  };

  // ── parts of the page ───────────────────────────────────────────────────

  const byId = (line) => line.id;
  const parts = new Map();
  const department = (code) => {
    if (!parts.has(code)) {
      const title = h('h2', {});
      const list = h('ul', { class: 'shopping' });
      const rows = keptRows(byId, row);
      parts.set(code, {
        element: h('section', { class: 'department' }, title, list),
        draw: (group) => {
          title.textContent = group.title;
          rows(list, group.lines);
        },
      });
    }
    return parts.get(code);
  };
  const departments = h('div', {});
  const drawDepartments = (groups) => {
    const wanted = groups.map((group) => {
      const part = department(group.code);
      part.draw(group);
      return part.element;
    });
    for (const element of [...departments.children]) if (!wanted.includes(element)) element.remove();
    wanted.forEach((element, index) => {
      if (departments.children[index] !== element) departments.insertBefore(element, departments.children[index] ?? null);
    });
  };

  const basketList = h('ul', { class: 'shopping' });
  // Closed: after a big shop the button would be under fifty rows.
  const basketTitle = folded('basket', basketList);
  const basketRows = keptRows(byId, (line) => boxRow(line));
  const putAway = h('button', { onclick: () => stock() });
  const putAwayNote = h('p', { class: 'meta' });
  const basket = h('section', { class: 'department basket' },
    basketTitle.element, putAway, putAwayNote, basketList);

  const homeTitle = h('summary', {});
  const homeList = h('ul', { class: 'ingredients' });
  const homeRows = keptRows(byId, (line) =>
    h('li', {}, h('span', { class: 'quantity' }, line.quantity ?? ''), h('span', { class: 'thing' }, tied(line.name)),
      line.had ? h('button', {
        type: 'button', class: 'chip', 'aria-label': `${line.name}: přece koupit`, onclick: () => untick(line, line.marks),
      }, 'Přece koupit') : h('button', {
        type: 'button', class: 'chip', 'aria-label': `${line.name}: koupit`,
        onclick: (event) => !isMistake(`buy ${line.id}`, event) && buy(line),
      }, 'Koupit')));
  const home = h('details', {}, homeTitle,
    h('p', { class: 'meta' }, 'Zkontrolujte, jestli to bude stačit. Co došlo, dáte na seznam tlačítkem Koupit.'), homeList);

  const missingList = h('ul', { class: 'names' });
  const missingRows = keptRows((meal) => meal.id, (meal) =>
    h('li', {}, h('a', { href: `#/jidla/${meal.id}/upravit` }, tied(meal.name))));
  const missing = h('div', { class: 'missing' }, h('span', {}, 'U těchto jídel chybí suroviny: '), missingList);

  // Only on a day when some of the list is for tonight and some is not.
  const daysLeft = h('p', { class: 'meta' });
  const daysChoice = choices({
    name: 'days', legend: 'Co ukázat', value: shop.isOnlyTonight() ? 'tonight' : 'all',
    options: [['all', 'Všechno'], ['tonight', 'Jen na dnešek']],
    onpick: (value) => {
      shop.showOnlyTonight(value === 'tonight');
      refresh();
    },
  });
  const daysSwitch = h('div', { class: 'days', hidden: true }, daysChoice, daysLeft);
  /** Decides what is shown. The kept list may be from yesterday, or of another week. */
  const drawDays = () => {
    const today = todayHere();
    const isNow = page.today === today && page.monday <= today && today < addDays(page.monday, 7);
    const { tonight, later } = daysOf(lines);
    const wasTonight = isTonight;
    isTonight = isNow && later > 0 && shop.isOnlyTonight();
    daysSwitch.hidden = !isTonight && !(isNow && tonight && later);
    daysLeft.hidden = !isTonight;
    daysLeft.textContent = `${plural(later, 'další věc je', 'další věci jsou', 'dalších věcí je')} na jindy.`;
    for (const input of daysChoice.querySelectorAll('input')) input.checked = (input.value === 'tonight') === isTonight;
    return isTonight !== wasTonight;
  };

  const nothing = h('p', { class: 'nothing' });
  const share = h('button', { class: 'plain', onclick: () => send() }, 'Poslat seznam jako text');
  const reminder = h('p', { class: 'reminder' });
  const header = h('div', {});
  const status = h('p', { class: 'status', role: 'status' });
  const staples = staplesCard(() => shop.sync());

  let said = '';
  let saidTimer = 0;
  const adding = addingForm({
    known: () => ({ page, lines }),
    add: (things) => {
      for (const text of things) change({ kind: 'add', text });
      said = `Přidáno: ${things.length > 1 ? plural(things.length, 'věc', 'věci', 'věcí') : things[0]}`;
      clearTimeout(saidTimer);
      saidTimer = setTimeout(() => {
        said = '';
        drawStatus();
      }, SAID_MS);
      drawStatus();
    },
  });
  const content = h('section', { class: 'shop' },
    header,
    h('div', { class: 'bar' }, adding, status),
    reminder, daysSwitch, nothing, staples.element, departments, basket, missing, home, share, undo.element);

  const stock = async () => {
    const bought = lines.filter(isInBasket);
    const isFood = bought.some((line) => line.for_dinners);
    undo.hide();
    try {
      const rest = await shop.putAway(page.monday, putAwayOf(lines));
      const isLeft = rest.items.some((item) => item.bought && bought.some((line) => line.key === item.key));
      notice(isLeft ? 'Uklizeno. Co zůstalo v\u00a0košíku, se do seznamu Doma zapsat nedá.'
        : isFood ? 'Uklizeno. Suroviny na večeře jsou teď v\u00a0seznamu Doma.' : 'Uklizeno.');
    } catch (error) {
      if (!(error instanceof Unreachable)) throw error;
      notice('Teď není spojení. Košík na vás počká.');
    }
  };

  const send = async () => {
    await sendText(asText(shown), {
      copied: 'Seznam je zkopírovaný, stačí ho vložit do zprávy.', failed: 'Seznam se nepodařilo poslat.',
    });
  };

  // ── drawing ─────────────────────────────────────────────────────────────

  const drawBasket = ({ basket: bought, left }) => {
    const isOnline = shop.status().problem === null;
    const isFood = bought.some((line) => line.for_dinners);
    const isOwn = bought.some((line) => line.own.length);
    basket.hidden = !bought.length;
    basketTitle.say(`V košíku (${bought.length})`);
    basketRows(basketList, bought);
    putAway.textContent = isFood ? 'Uklidit nákup domů' : 'Uklidit z\u00a0košíku';
    putAway.className = left ? '' : 'primary';
    putAway.disabled = !isOnline;
    putAwayNote.textContent = !isOnline ? 'Uklidit nákup půjde, až bude spojení.'
      : isFood && isOwn ? 'Suroviny na večeře se zapíšou do Doma, co jste připsali sami, jen zmizí.' : '';
    putAwayNote.hidden = !putAwayNote.textContent;
  };

  const drawNothing = ({ left, bought }) => {
    nothing.hidden = left > 0 || bought > 0;
    if (nothing.hidden) return;
    nothing.replaceChildren(...(isTonight ? ['Na dnešní večeři už nic nechybí.'] : page.items.length
      ? ['Všechno potřebné na večeře je doma.']
      : ['Seznam se skládá z\u00a0naplánovaných večeří a\u00a0z\u00a0toho, co sem připíšete. ',
        h('a', { href: `#/tyden/${page.monday}` }, 'Otevřít jídelníček')]));
  };

  let week = '';
  const drawHeader = () => {
    // A kept list may be from before Monday.
    const today = todayHere();
    const current = page.monday <= today && today < addDays(page.monday, 7) ? page.monday : page.current;
    const now = `${page.monday} ${current}`;
    if (week !== now) header.replaceChildren(weekHeader('Nákup', 'nakup', page.monday, current));
    week = now;
  };

  let reminded = '';
  /**
   * One line about another week: what is to be bought sooner, or the later list that
   * was opened from the plan, or else what was not put away.
   */
  const drawReminder = () => {
    const sooner = shop.passedBy(page);
    const left = sooner ? leftForDinners(linesOf(sooner, shop.entries(sooner))) : 0;
    const later = shop.laterOpened(page);
    const older = page.not_put_away.filter((week) => !tidied.has(week)).at(-1);
    const link = (week, text) => h('a', { href: `#/nakup/${week}` }, text);
    const [now, ...content] = left ? [`${sooner.monday} ${left}`, link(sooner.monday, `Na tento týden ještě zbývá koupit ${left}`)]
      : later ? [`later ${later}`, link(later, `Dnes se nakupuje i na týden od ${dayMonth(later)}`)]
        // The button for the next one comes to the same place, where a second tap would hit it.
        : older ? [`${older} ${tidied.size}`, h('span', {}, link(older, `Nákup z\u00a0týdne od ${dayMonth(older)}`), ' ještě není uklizený.'),
          h('button', { type: 'button', class: 'chip', disabled: tidied.size > 0, onclick: () => tidy(older) }, 'Uklidit')]
          : [''];
    reminder.hidden = !now;
    if (now === reminded) return;
    reminded = now;
    reminder.replaceChildren(...content);
  };

  /** When the row with the focus leaves, the next one gets it. */
  const withFocus = (draw) => {
    const active = document.activeElement;
    const shownBoxes = () => [...content.querySelectorAll('ul:not([hidden]) > li input')];
    const boxes = shownBoxes();
    const next = boxes.slice(boxes.indexOf(active) + 1).map((box) => box.dataset.focus);
    draw();
    if (!boxes.includes(active) || document.activeElement !== document.body) return;
    const now = new Map(shownBoxes().map((box) => [box.dataset.focus, box]));
    now.get(next.find((id) => now.has(id)))?.focus({ preventScroll: true });
  };

  /** Shows the page with the changes made here. Rows in view stay where they are. */
  const refresh = () => {
    if (!page) return;
    // The lines of another week tell nothing.
    if (drawn !== page.monday) [visible, held, drawn] = [[], [], page.monday];
    const before = visible;
    lines = linesOf(page, shop.entries(page));
    const isOther = drawDays();
    visible = isTonight ? onlyTonight(lines) : lines;
    if (isOther) held = [];
    const ticked = isOther ? [] : newlyBought(before, visible);
    if (ticked.length) {
      held = [...held.filter((line) => !ticked.some((other) => other.id === line.id)), ...ticked];
    }
    shown = sorted(page, visible, held);
    const draw = () => {
      drawHeader();
      drawReminder();
      drawNothing(shown);
      drawDepartments(shown.departments);
      drawBasket(shown);
      missingRows(missingList, page.without_ingredients);
      const stocked = shown.home;
      homeRows(homeList, stocked);
      homeTitle.textContent = `Doma už je (${stocked.length})`;
      home.hidden = !stocked.length;
      missing.hidden = !page.without_ingredients.length;
      share.hidden = !shown.left;
      staples.draw(shop.status().problem ? [] : page.staples);
    };
    const rows = sliding(content, () => withFocus(draw));
    if (rows.size) moved = { rows, at: performance.now() };
    drawStatus();
    if (held.length) release.after(HELD_MS, letGo);
  };
  const drawStatus = () => {
    const text = said || statusText(shown, shop.status(), isTonight);
    if (status.textContent !== text) status.textContent = text;
  };
  const letGo = () => {
    held = [];
    refresh();
  };

  const release = calmOf(content);
  const news = calmOf(content);
  let isOpen = false;
  let arrived;
  const isHere = new Promise((resolve) => { arrived = resolve; });
  let wasShown = false;
  let latest = null;
  const update = ({ page: fresh }) => {
    if (wasShown && !content.isConnected) {
      shop.leave();
      return;
    }
    if (!isOpen) {
      page = fresh ?? page;
      if (fresh) arrived();
      return;
    }
    if (fresh) latest = fresh;
    if (shown) drawStatus();
    news.after(CALM_MS, () => {
      page = latest ?? page;
      refresh();
    });
  };

  // ── the first look ──────────────────────────────────────────────────────

  shop.watch(asked, { update, refused: (messages) => notice(messages[0]) });
  const known = shop.known(asked);
  const { problem } = shop.status();
  const first = shop.sync();
  // Whoever has to log in would only see the list for a moment.
  const patience = known && problem !== 'login' && wait(problem === 'offline' ? 0 : PATIENCE_MS);
  await Promise.race([first, isHere, patience].filter(Boolean));
  page ??= known;
  if (!page) throw shop.status().problem === 'offline' ? new Unreachable() : new ApiError('Server má potíže. Zkuste to za chvíli znovu.');
  // An error that comes later is one of the page that is already open.
  first.then();
  refresh();
  isOpen = true;
  requestAnimationFrame(() => { wasShown = true; });
  return content;
}
