import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { watchMenus } from "./menus.ts";

/** A header with the Links menu and the appearance menu, as flare-server draws it. */
const HEADER = `
<header class="bar">
  <div class="row">
    <details class="links-menu"><summary>Links</summary><div class="menu"><a href="https://a.example/">A</a><a href="https://b.example/">B</a></div></details>
    <nav aria-label="Flare"><a href="/inbox">Inbox</a></nav>
  </div>
  <details class="appearance"><summary class="who">BO</summary><div class="menu"><form><button>System</button><button>Light</button><button>Dark</button></form></div></details>
</header>
<main><a href="#x">After</a></main>`;

let stop: () => void;

function details(name: string): HTMLDetailsElement {
  const found = document.querySelector<HTMLDetailsElement>(`details.${name}`);
  if (!found) throw new Error(`no ${name} menu`);
  return found;
}

function summary(menu: HTMLDetailsElement): HTMLElement {
  const found = menu.querySelector<HTMLElement>("summary");
  if (!found) throw new Error("no summary");
  return found;
}

/** The element of `menu` at `index` among those that `selector` matches. */
function nth(menu: ParentNode, selector: string, index: number): HTMLElement {
  const found = menu.querySelectorAll(selector)[index];
  if (!(found instanceof HTMLElement)) throw new Error(`no ${selector} at ${index}`);
  return found;
}

function pressEscape(target: Element) {
  target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
}

beforeEach(() => {
  document.body.innerHTML = HEADER;
  stop = watchMenus(document);
});

afterEach(() => {
  stop();
});

describe("Escape", () => {
  it("closes the open menu from an item and returns focus to its summary", () => {
    const menu = details("appearance");
    menu.open = true;
    const dark = nth(menu, "button", 2);
    dark.focus();
    pressEscape(dark);
    expect(menu.open).toBe(false);
    expect(document.activeElement).toBe(summary(menu));
  });

  it("closes the open menu from its summary", () => {
    const menu = details("links-menu");
    menu.open = true;
    summary(menu).focus();
    pressEscape(summary(menu));
    expect(menu.open).toBe(false);
    expect(document.activeElement).toBe(summary(menu));
  });

  it("closes an open menu when focus is outside every menu", () => {
    const menu = details("appearance");
    menu.open = true;
    pressEscape(document.body);
    expect(menu.open).toBe(false);
    expect(document.activeElement).toBe(summary(menu));
  });

  it("leaves a closed menu and focus alone, and lets another key through", () => {
    const menu = details("appearance");
    const after = nth(document, "main a", 0);
    after.focus();
    pressEscape(document.body);
    expect(menu.open).toBe(false);
    expect(document.activeElement).toBe(after);
    menu.open = true;
    summary(menu).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(menu.open).toBe(true);
  });
});

describe("focus leaving a menu", () => {
  it("closes the menu when focus moves to an element outside it", () => {
    const menu = details("links-menu");
    menu.open = true;
    const last = nth(menu, "a", 1);
    last.focus();
    nth(document, "nav a", 0).focus();
    expect(menu.open).toBe(false);
  });

  it("keeps the menu open while focus moves between its own items", () => {
    const menu = details("links-menu");
    menu.open = true;
    nth(menu, "a", 0).focus();
    nth(menu, "a", 1).focus();
    expect(menu.open).toBe(true);
  });

  it("keeps the menu open when focus leaves for no element, as a click on a menu item in Safari does", () => {
    const menu = details("appearance");
    menu.open = true;
    const light = nth(menu, "button", 1);
    light.focus();
    light.blur();
    expect(menu.open).toBe(true);
  });
});

describe("a press outside", () => {
  it("closes an open menu when the press lands outside it, and keeps it open for a press inside", () => {
    const menu = details("appearance");
    menu.open = true;
    const inside = nth(menu, "button", 0);
    inside.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    expect(menu.open).toBe(true);
    document
      .querySelector("main")
      ?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    expect(menu.open).toBe(false);
  });
});
