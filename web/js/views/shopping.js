import { ApiError, Unreachable } from '../api.js';
import { calmOf } from '../calm.js';
import { everyTap, h, icon, keptRows, notice } from '../dom.js';
import { addDays, dayMonth, plural, tied, todayHere } from '../format.js';
import { asText, linesOf, newlyBought, sorted, tickOf } from '../lines.js';
import { sliding } from '../refresh.js';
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

  const boxRow = (line, extra) => h('li', { class: line.bought && 'bought' },
    h('label', { class: 'check' },
      h('input', { type: 'checkbox', checked: line.bought, 'data-focus': line.id, onchange: (event) => toggle(line, event) }),
      h('span', { class: 'thing' }, tied(line.name)),
      h('span', { class: 'quantity' }, line.quantity ?? '')),
    extra);
  const row = (line) => boxRow(line, h('button', {
    type: 'button', class: 'icon-button', 'aria-label': `Víc o\u00a0položce ${line.name}`,
    onclick: (event) => !isMistake(`more ${line.id}`, event) && openLine(line, page.departments, change),
  }, icon('more')));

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
  const untick = (line, marks) => {
    undo.hide();
    change({ kind: 'untick', week: page.monday, key: line.key, marks });
  };
  const undo = undoBar(({ line, marks }) => untick(line, marks));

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

  const basketTitle = h('span', {});
  const basketList = h('ul', { class: 'shopping', id: 'basket', hidden: true });
  // Closed: after a big shop the button would be under fifty rows.
  const basketSwitch = h('button', {
    type: 'button', 'aria-expanded': 'false', 'aria-controls': 'basket', 'data-focus': 'basket',
    onclick: everyTap(() => {
      basketList.hidden = !basketList.hidden;
      basketSwitch.setAttribute('aria-expanded', String(!basketList.hidden));
    }),
  }, basketTitle, icon('next'));
  const basketRows = keptRows(byId, (line) => boxRow(line));
  const putAway = h('button', { onclick: () => stock() });
  const putAwayNote = h('p', { class: 'meta' });
  const basket = h('section', { class: 'department basket' },
    h('h2', {}, basketSwitch), putAway, putAwayNote, basketList);

  const homeTitle = h('summary', {});
  const homeList = h('ul', { class: 'ingredients' });
  const homeRows = keptRows(byId, (line) =>
    h('li', {}, h('span', { class: 'quantity' }, line.quantity ?? ''), h('span', {}, tied(line.name))));
  const home = h('details', {}, homeTitle,
    h('p', { class: 'meta' }, 'Jen zkontroluj, jestli to bude stačit.'), homeList);

  const missingList = h('ul', { class: 'names' });
  const missingRows = keptRows((meal) => meal.id, (meal) =>
    h('li', {}, h('a', { href: `#/jidla/${meal.id}/upravit` }, tied(meal.name))));
  const missing = h('div', { class: 'missing' }, h('span', {}, 'U těchto jídel chybí suroviny: '), missingList);

  const nothing = h('p', { class: 'nothing' });
  const share = h('button', { class: 'plain', onclick: () => send() }, 'Poslat seznam jako text');
  const reminder = h('p', { class: 'reminder' });
  const header = h('div', {});
  const status = h('p', { class: 'status', role: 'status' });
  const staples = staplesCard(async (save) => {
    await save();
    await shop.sync();
  });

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
    reminder, nothing, staples.element, departments, basket, missing, home, share, undo.element);

  const stock = async () => {
    const bought = lines.filter((line) => line.bought);
    const isFood = bought.some((line) => line.for_dinners);
    undo.hide();
    try {
      const rest = await shop.putAway(page.monday, {
        keys: bought.filter((line) => line.for_dinners).map((line) => line.key),
        own: bought.flatMap((line) => line.own.flatMap((wish) => wish.ids)),
      });
      const isLeft = rest.items.some((item) => item.bought && bought.some((line) => line.key === item.key));
      notice(isLeft ? 'Uklizeno. Co zůstalo v\u00a0košíku, se do seznamu Doma zapsat nedá.'
        : isFood ? 'Uklizeno. Suroviny na večeře jsou teď v\u00a0seznamu Doma.' : 'Uklizeno.');
    } catch (error) {
      if (!(error instanceof Unreachable)) throw error;
      notice('Teď není spojení. Košík na tebe počká.');
    }
  };

  const send = async () => {
    const text = asText(shown);
    try {
      if (navigator.share) await navigator.share({ text });
      else {
        await navigator.clipboard.writeText(text);
        notice('Seznam je zkopírovaný, stačí ho vložit do zprávy.');
      }
    } catch (error) {
      // Closed without sending is all right.
      if (error.name !== 'AbortError') notice('Seznam se nepodařilo poslat.');
    }
  };

  // ── drawing ─────────────────────────────────────────────────────────────

  const drawBasket = ({ basket: bought, left }) => {
    const isOnline = shop.status().problem === null;
    const isFood = bought.some((line) => line.for_dinners);
    const isOwn = bought.some((line) => line.own.length);
    basket.hidden = !bought.length;
    basketTitle.textContent = `V košíku (${bought.length})`;
    basketRows(basketList, bought);
    putAway.textContent = isFood ? 'Koupené přesunout do Doma' : 'Uklidit z\u00a0košíku';
    putAway.className = left ? '' : 'primary';
    putAway.disabled = !isOnline;
    putAwayNote.textContent = !isOnline ? 'Uklidit nákup půjde, až bude spojení.'
      : isFood && isOwn ? 'Suroviny na večeře přejdou do Doma, co se přidalo ručně, jen zmizí.' : '';
    putAwayNote.hidden = !putAwayNote.textContent;
  };

  const drawNothing = ({ left, bought }) => {
    nothing.hidden = left > 0 || bought > 0;
    if (nothing.hidden) return;
    nothing.replaceChildren(...(page.items.length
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
    const older = page.not_put_away.at(-1);
    reminder.hidden = !older;
    if (older && reminder.dataset.week !== older) {
      reminder.dataset.week = older;
      reminder.replaceChildren(`Nákup z\u00a0týdne od ${dayMonth(older)} ještě není uklizený. `,
        h('a', { href: `#/nakup/${older}` }, 'Uklidit'));
    }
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
    if (drawn !== page.monday) [lines, held, drawn] = [[], [], page.monday];
    const before = lines;
    lines = linesOf(page, shop.entries(page));
    const ticked = newlyBought(before, lines);
    if (ticked.length) {
      held = [...held.filter((line) => !ticked.some((other) => other.id === line.id)), ...ticked];
    }
    shown = sorted(page, lines, held);
    const draw = () => {
      drawHeader();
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
    const text = said || statusText(shown, shop.status());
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
  if (!page) throw shop.status().problem === 'offline' ? new Unreachable() : new ApiError('Server má potíže. Zkus to za chvíli znovu.');
  // An error that comes later is one of the page that is already open.
  first.then();
  refresh();
  isOpen = true;
  requestAnimationFrame(() => { wasShown = true; });
  return content;
}
