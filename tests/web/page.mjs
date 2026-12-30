// A stand-in for the page, as much of it as the drawing of a card needs.

/** What the page was scrolled to, the last one at the end. */
export const scrolledTo = [];

class Element {
  constructor(tag) {
    Object.assign(this, { tag, children: [], attributes: new Map(), listeners: {}, hidden: false, inert: false });
  }

  setAttribute(name, value) { this.attributes.set(name, value); }
  getAttribute(name) { return this.attributes.get(name) ?? null; }
  toggleAttribute(name, isOn) { if (isOn) this.attributes.set(name, ''); else this.attributes.delete(name); }
  set className(names) { this.setAttribute('class', names); }
  get classList() { return { add: (name) => this.setAttribute('class', `${this.getAttribute('class') ?? ''} ${name}`.trim()) }; }
  addEventListener(type, listener) { this.listeners[type] = listener; }
  append(...children) { for (const child of children) this.insertBefore(child, null); }
  contains(other) { return other === this || Boolean(other?.parent && this.contains(other.parent)); }
  get isConnected() { return document.body.contains(this); }
  get childNodes() { return this.children; }

  insertBefore(child, before) {
    if (child instanceof Element) child.parent = this;
    this.children.splice(before ? this.children.indexOf(before) : this.children.length, 0, child);
  }

  replaceChildren(...children) {
    for (const child of this.children) if (child instanceof Element) child.parent = null;
    this.children = [];
    this.append(...children);
  }

  replaceWith(other) {
    this.parent.insertBefore(other, this);
    this.remove();
  }

  /** Knows only `.name` and `[name]`; of anything else there is none. */
  querySelector(selector) {
    const [, name] = /^\.([\w-]+)$/.exec(selector) ?? [];
    if (name) return this.all.find((element) => element.getAttribute('class')?.split(' ').includes(name)) ?? null;
    const [, attribute] = /^\[([\w-]+)\]$/.exec(selector) ?? [];
    return (attribute && this.all.find((element) => element.getAttribute(attribute) !== null)) || null;
  }

  scrollIntoView() { scrolledTo.push(this); }
  getBoundingClientRect() { return { top: 0 }; }
  showModal() {}
  remove() {
    this.parent.children = this.parent.children.filter((child) => child !== this);
    this.parent = null;
  }

  get textContent() { return this.children.map((child) => child.textContent ?? child).join(''); }
  set textContent(text) { this.children = [text]; }

  /** All elements in it. */
  get all() { return this.children.flatMap((child) => (child instanceof Element ? [child, ...child.all] : [])); }

  /** Knows only `[name="value"]` and tags; of anything else there is none. */
  querySelectorAll(selector) {
    const [, name, value] = /^\[([\w-]+)="(.*)"\]$/.exec(selector) ?? [];
    if (!name) return this.all.filter(({ tag }) => tag === selector);
    return this.all.filter((element) => element.getAttribute(name) === value);
  }

  /** What a finger does: nothing where the page takes no taps. Ends when the listener does. */
  async tap() {
    for (let element = this; element; element = element.parent) if (element.inert || element.hidden) return;
    await this.listeners.click({ type: 'click', detail: 1 });
  }
}

globalThis.document = {
  activeElement: null,
  createElement: (tag) => new Element(tag),
  createElementNS: (_, tag) => new Element(tag),
  addEventListener: () => {},
  body: new Element('body'),
};
globalThis.addEventListener = () => {};
globalThis.matchMedia = () => ({ matches: true });
globalThis.scrollY = 0;
globalThis.innerHeight = 700;
globalThis.requestAnimationFrame = (draw) => setTimeout(draw);
globalThis.ResizeObserver = class { observe() {} };

/** The button with this text. */
export const button = (element, text) => element.all.find(({ tag, textContent }) => tag === 'button' && textContent === text);
