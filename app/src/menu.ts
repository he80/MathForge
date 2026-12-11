// Menus that work from the keyboard (WCAG 2.1.1, 4.1.2; WAI-ARIA menu button pattern): the
// button says it opens a menu and whether it is open; opened from the keyboard, the first item
// takes the focus; arrows, Home and End move between items; Escape closes the menu and returns
// to its button; Tab closes it and moves on.
import { useEffect, useRef, type KeyboardEvent, type MouseEvent } from "react";

const ITEMS = '[role^="menuitem"]:not(:disabled)';

/** The keyboard of an open menu. `close(true)` also puts the focus back on its button. */
export function menuKeyDown(e: KeyboardEvent<HTMLElement>, close: (refocus: boolean) => void) {
  const items = [...e.currentTarget.querySelectorAll<HTMLElement>(ITEMS)];
  if (!items.length) return;
  const i = items.indexOf(document.activeElement as HTMLElement);
  const go = (k: number) => {
    e.preventDefault();
    items[(k + items.length) % items.length]!.focus();
  };
  if (e.key === "ArrowDown" || e.key === "ArrowRight") go(i + 1);
  else if (e.key === "ArrowUp" || e.key === "ArrowLeft") go(i < 0 ? items.length - 1 : i - 1);
  else if (e.key === "Home") go(0);
  else if (e.key === "End") go(items.length - 1);
  else if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    close(true);
  } else if (e.key === "Tab") close(false);
}

/** Focuses a menu's first item. */
export function focusFirstItem(menu: Element | null) {
  menu?.querySelector<HTMLElement>(ITEMS)?.focus();
}

/** Props for a menu button and its menu, around the caller's own open state. */
export function useMenu(open: boolean, setOpen: (open: boolean) => void) {
  const trigger = useRef<HTMLButtonElement | null>(null);
  const menu = useRef<HTMLDivElement | null>(null);
  const fromKeys = useRef(false);
  const setOpenRef = useRef(setOpen);
  setOpenRef.current = setOpen;
  useEffect(() => {
    if (!open) return;
    if (fromKeys.current) focusFirstItem(menu.current);
    fromKeys.current = false;
    // Escape closes it wherever the focus is (a menu opened with the mouse leaves it outside).
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const inside = !!menu.current?.contains(document.activeElement);
      setOpenRef.current(false);
      if (inside) trigger.current?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) trigger.current?.focus();
  };
  return {
    trigger: {
      ref: trigger,
      "aria-haspopup": "menu" as const,
      "aria-expanded": open,
      onClick: (e: MouseEvent) => {
        // detail 0: Enter or Space, not a pointer click.
        fromKeys.current = e.detail === 0;
        setOpen(!open);
      },
      onKeyDown: (e: KeyboardEvent) => {
        if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !open) {
          e.preventDefault();
          fromKeys.current = true;
          setOpen(true);
        }
      },
    },
    menu: {
      ref: menu,
      role: "menu" as const,
      onKeyDown: (e: KeyboardEvent<HTMLElement>) => menuKeyDown(e, close),
      // An item chosen with the focus on it (keyboard, or a click that focused it): the focus goes
      // back to the menu's button before the item acts, so a dialog it opens returns there.
      onClickCapture: () => {
        if (menu.current?.contains(document.activeElement)) trigger.current?.focus();
      },
    },
  };
}
