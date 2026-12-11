import { createSignal } from "solid-js";
import { transition } from "../ui/motion";

const [drawerOpen, setDrawerOpen] = createSignal(false);

export { drawerOpen };

/** Matches the width in sidebar.css where the sidebar turns into a drawer. */
export const DRAWER_QUERY = "(max-width: 720px)";

let menuButton: HTMLButtonElement | undefined;

/** The narrow-screen Menu button registers itself so a closing drawer can hand the focus back. */
export function registerMenuButton(button: HTMLButtonElement | undefined) {
  menuButton = button;
}

// Set by hand, not through a reactive binding: Solid applies signal writes later, and the Menu button
// must not sit inside an inert page at the moment it takes the focus back.
function setPageInert(inert: boolean) {
  const stage = document.querySelector<HTMLElement>(".stage");
  if (stage) stage.inert = inert;
}

export function openDrawer() {
  setPageInert(true);
  transition("drawer", () => setDrawerOpen(true));
}

/** `restoreFocus` is false when something else takes the focus next, such as the search dialog. */
export function closeDrawer(restoreFocus = true) {
  if (!drawerOpen()) return;
  setPageInert(false);
  transition("drawer", () => setDrawerOpen(false));
  if (restoreFocus) menuButton?.focus();
}
