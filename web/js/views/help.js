// How it works: by what somebody wants to do, in the words of the buttons. It needs
// nothing of the server but the video.

import { folded, h, icon } from '../dom.js';
import { tied } from '../format.js';

/** Each is folded under its title. What stands in „“ is written the same on a button or a title. */
export const SECTIONS = [
  ['Co dnes k večeři', [
    'Dnes nabídne tři jídla. Klepnutím na fotku jedno vyberete.',
    '„Poslat“ pošle otázku druhému a vybrat pak může kterýkoli z vás. „Nic z toho“ přinese jiná tři.',
    'Je na naplánovanou večeři pozdě? Klepněte na „Něco jiného“ a na „Nestíháme“. Aplikace zkusí najít něco rychlého z toho, co je doma, a původní večeři přesune.',
  ]],
  ['Plán na týden', [
    'V Týdnu klepněte na „Naplánovat týden“, vyberte dny a dejte „Začít“.',
    'U každého dne odpovíte „Beru“, nebo „Nemáme chuť“. Na konci plán potvrdí „Uložit týden“, do té doby se nic nezmění.',
    'Dva dny prohodíte tužkou u dne a volbou „Přesunout na jiný den“.',
  ]],
  ['Nákup', [
    'Seznam se složí sám z naplánovaných večeří. Cokoli dalšího připíšete nahoře.',
    'Co máte v košíku, odškrtněte. Omyl spraví „Vrátit“, později řádek „V košíku“ dole.',
    'U masa a ryb na pozdější den uvidíte „kupte později nebo zamražte“.',
    'Až nákup přinesete, klepněte v Nákupu na „Uklidit nákup domů“. Aplikace pak ví, co už máte.',
  ]],
  ['V obchodě bez signálu', [
    'Seznam, který telefon naposledy viděl, funguje dál. Odškrtávat i připisovat jde normálně.',
    'Změny počkají v telefonu a odešlou se, až bude signál. Teprve potom je uvidí i druhý telefon.',
    'Kdo je v obchodě, se zase nedozví, co mezitím doma na seznamu změníte. Raději mu to řekněte.',
  ]],
  ['Co máme doma', [
    'Do Doma zapište, co je v lednici a ve spíži. Co se nakoupí a uvaří, si aplikace hlídá sama.',
    'Klepnutím na surovinu označíte, co je potřeba spotřebovat. Jídla z ní se pak nabízejí přednostně.',
    'Sůl, olej a podobné vyberte v „Co máme doma vždycky“ a nákup je přestane psát.',
    'Když po zrušené večeři zbude maso, Dnes se zeptá, co s ním. Po „Dali jsme do mrazáku“ s ním počítá dál a den předem připomene, že ho máte vyndat.',
  ]],
  ['Vaření podle receptu', [
    '„Vařit“ ukazuje jeden krok za druhým velkým písmem. Dál se jde tlačítkem „Další“, množství jsou pod „Suroviny“.',
    'Kde je v kroku čas, spustíte ho tlačítkem „Odpočítat“. Pípne, jen dokud je aplikace otevřená a displej svítí. Ztišený telefon mlčí.',
    'Vaření jde zavřít křížkem. Dnes vás pak vrátí na stejný krok.',
  ]],
  ['Host nejí maso', [
    'Klepněte u dnešní večeře na počet porcí, v Týdnu na tužku u dne, a zaškrtněte „Bez masa“. Platí to jen pro ten večer.',
    'Když na dnešek ještě nic vybrané není, klepněte nahoře na „Celá rodina“ nebo „My dva“ a pak na „Bez masa“.',
    'Nabízet se pak budou jen jídla bez masa, uzenin, ryb a vývaru z masa. Když už je v plánu jídlo s masem, zůstane tam a Dnes i Týden to napíšou.',
    'Aplikace to pozná ze surovin. Sýry počítá jako bez masa, i když v některých je syřidlo. Samotný vývar bere jako masový, pište proto zeleninový vývar.',
    'Když se u jídla splete, dejte v receptu „Upravit“ a dole řádek „Bez masa“.',
  ]],
  ['Když to dopadne jinak', [
    'Včera se nevařilo? Pod otázkou, jaké to bylo, klepněte na „Nakonec jsme nevařili“. Pak vyberte „Dáme si to dnes“, nebo jiný den.',
    'Dnes se nebude vařit? „Přesunout“ a „Dnes nevaříme“ dá večeři na nejbližší volný den.',
    'Kdo chce vařit jednou na dva večery, klepne u dnešní večeře na počet porcí a na „Uvařit i na zítra“. Nákup s tím počítá.',
    'Spletli jste se? Skoro všude je hned po klepnutí „Vrátit“.',
  ]],
  ['Dva telefony', [
    'Oba telefony mají stejný plán, nákup i zásoby. Přihlašuje se stejným heslem.',
    'Otevřený Nákup, Doma i nabídka tří jídel se samy obnoví do čtvrt minuty.',
    'Týden ukáže změny z druhého telefonu, až ho otevřete znovu.',
    'Upozornění aplikace neposílá. Co je nového, uvidíte, když ji otevřete.',
  ]],
  ['Přidání na plochu iPhonu', [
    'Otevřete aplikaci v Safari, klepněte na Sdílet a vyberte Přidat na plochu. Sdílet může být schované pod třemi tečkami.',
    'Ikona má vlastní přihlášení. Jednou z ní otevřete Nákup, ať ho máte i bez signálu.',
    'Na nákup pak choďte s ikonou: co si uloží Safari, to telefon po týdnu bez použití maže.',
  ]],
];

const VIDEO = '/video/help.mp4';
const PICTURE = '/video/help.jpg';

/** Never plays by itself, and is not in the phone: without a connection it says so. */
function video() {
  const note = h('div', { class: 'reminder', role: 'status', hidden: true },
    h('span', {}, tied('Video potřebuje spojení. Všechno ostatní na téhle stránce funguje i bez něj.')),
    h('button', { type: 'button', class: 'chip', onclick: () => show(true) }, 'Zkusit znovu'));
  const player = h('video', {
    controls: true, playsinline: true, muted: true, preload: 'none', poster: PICTURE, src: VIDEO,
    'aria-label': 'Ukázka bez zvuku: výběr večeře, plán týdne, nákup a vaření',
    onerror: () => show(false),
  });
  const show = (isThere) => {
    if (isThere) player.load();
    player.hidden = !isThere;
    note.hidden = isThere;
  };
  if (navigator.onLine === false) show(false);
  return [player, note];
}

export async function help() {
  dismiss();
  return h('section', { class: 'help' },
    h('h1', {}, 'Jak to funguje'),
    h('p', { class: 'meta' }, 'Klepněte na to, co zrovna řešíte. Dole je krátké video.'),
    SECTIONS.map(([title, says], index) => {
      const content = h('div', {}, says.map((text) => h('p', {}, tied(text))));
      const { element, say } = folded(`help-${index}`, content);
      say(title);
      return h('div', { class: 'topic' }, element, content);
    }),
    h('h2', {}, 'Video'),
    h('p', { class: 'meta' }, 'Týden ve dvou za půl minuty, bez zvuku.'),
    video());
}

// ── the way here ─────────────────────────────────────────────────────────

const KEY = 'menu-help';
/** Also when it cannot be stored: then it is quiet until the app is opened again. */
let isKnown = false;

function dismiss() {
  isKnown = true;
  try {
    localStorage.setItem(KEY, 'known');
  } catch { /* it will be offered once more */ }
}

function wasOffered() {
  try {
    return isKnown || localStorage.getItem(KEY) !== null;
  } catch {
    return true;
  }
}

/** A line for whoever has not been here yet, or null. It is gone once it was used or closed. */
export function helpLine() {
  if (wasOffered()) return null;
  const line = h('div', { class: 'question beside' },
    h('p', {}, 'Poprvé tady? ', h('a', { href: '#/navod' }, 'Jak to funguje')),
    h('button', {
      class: 'icon-button', 'aria-label': 'Skrýt odkaz na nápovědu',
      onclick: () => {
        dismiss();
        line.remove();
      },
    }, icon('close')));
  return line;
}
