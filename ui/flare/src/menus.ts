// The header menus entry, which every hosted page with the header loads:
// the Links menu and the appearance menu are `<details>` elements, which
// open and close without a script. This script adds what a menu needs
// beyond that. Escape closes the open menu and puts focus back on the
// summary that opened it. Focus moving to an element outside a menu, such
// as a Tab past its last item, closes it, and so does a press outside it.
// Focus leaving for no element is not enough: Safari does not focus a
// pressed button, so the focus leaves the menu as its button is pressed,
// and closing then would hide the button before the click lands. The entry
// also shows each server date in the reader's time zone (dates.ts).

import { showDates } from "./dates.ts";

/** The header menus in `root`. */
function headerMenus(root: Document): HTMLDetailsElement[] {
  return [...root.querySelectorAll<HTMLDetailsElement>("header.bar details")];
}

/** The open header menu that holds `target`, or else any open one. */
function openMenu(root: Document, target: EventTarget | null): HTMLDetailsElement | undefined {
  const open = headerMenus(root).filter((menu) => menu.open);
  return open.find((menu) => target instanceof Node && menu.contains(target)) ?? open[0];
}

/**
 * Watches the header menus of `root` and returns the function that stops
 * watching them.
 */
export function watchMenus(root: Document): () => void {
  const keydown = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    const menu = openMenu(root, event.target);
    if (!menu) return;
    menu.open = false;
    menu.querySelector("summary")?.focus();
  };
  const focusout = (event: FocusEvent) => {
    const next = event.relatedTarget;
    if (!(next instanceof Node)) return;
    for (const menu of headerMenus(root)) {
      if (menu.open && event.target instanceof Node && menu.contains(event.target)) {
        if (!menu.contains(next)) menu.open = false;
      }
    }
  };
  const pointerdown = (event: PointerEvent) => {
    for (const menu of headerMenus(root)) {
      if (menu.open && !(event.target instanceof Node && menu.contains(event.target))) {
        menu.open = false;
      }
    }
  };
  root.addEventListener("keydown", keydown);
  root.addEventListener("focusout", focusout);
  root.addEventListener("pointerdown", pointerdown);
  return () => {
    root.removeEventListener("keydown", keydown);
    root.removeEventListener("focusout", focusout);
    root.removeEventListener("pointerdown", pointerdown);
  };
}

if (typeof document !== "undefined") {
  watchMenus(document);
  showDates(document);
}
