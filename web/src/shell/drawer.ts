import { createSignal } from "solid-js";

const [drawerOpen, setDrawerOpen] = createSignal(false);

export { drawerOpen };

let menuButton: HTMLButtonElement | undefined;

/** The narrow-screen Menu button registers itself so a closing drawer can hand the focus back. */
export function registerMenuButton(button: HTMLButtonElement | undefined) {
  menuButton = button;
}

export function openDrawer() {
  setDrawerOpen(true);
}

/** `restoreFocus` is false when something else takes the focus next, such as the search dialog. */
export function closeDrawer(restoreFocus = true) {
  if (!drawerOpen()) return;
  setDrawerOpen(false);
  if (restoreFocus) menuButton?.focus();
}
