// A stand-in for the page, as much of it as the drawing of a card needs.

class Element {
  constructor(tag) {
    Object.assign(this, { tag, children: [], attributes: new Map(), listeners: {}, hidden: false, inert: false });
  }

  setAttribute(name, value) { this.attributes.set(name, value); }
  getAttribute(name) { return this.attributes.get(name) ?? null; }
  addEventListener(type, listener) { this.listeners[type] = listener; }
  append(...children) { for (const child of children) this.insertBefore(child, null); }
  contains() { return false; }

  insertBefore(child, before) {
    if (child instanceof Element) child.parent = this;
    this.children.splice(before ? this.children.indexOf(before) : this.children.length, 0, child);
  }

  remove() { this.parent.children = this.parent.children.filter((child) => child !== this); }

  get textContent() { return this.children.map((child) => child.textContent ?? child).join(''); }
  set textContent(text) { this.children = [text]; }

  /** All elements in it. */
  get all() { return this.children.flatMap((child) => (child instanceof Element ? [child, ...child.all] : [])); }

  /** Knows only `[name="value"]`. */
  querySelectorAll(selector) {
    const [, name, value] = /^\[([\w-]+)="(.*)"\]$/.exec(selector);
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
  addEventListener: () => {},
};
globalThis.ResizeObserver = class { observe() {} };

/** The button with this text. */
export const button = (element, text) => element.all.find(({ tag, textContent }) => tag === 'button' && textContent === text);
