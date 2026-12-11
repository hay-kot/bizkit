import { createSignal } from "solid-js";
import { transition } from "./ui/motion";

// The app routes on the client; the server answers every page path with index.html.
const [location, setLocation] = createSignal(currentLocation());

function currentLocation() {
  return { path: window.location.pathname, query: new URLSearchParams(window.location.search) };
}

/** A new path moves the page in; a query change (a tab, a filter) or a redirect does not. */
function show(animate: boolean) {
  if (!animate || window.location.pathname === location().path) {
    setLocation(currentLocation());
    return;
  }
  const before = document.querySelector(".page");
  transition("page", () => setLocation(currentLocation()), {
    ready: () => {
      const now = document.querySelector(".page");
      return !!now && now !== before;
    },
  });
}

window.addEventListener("popstate", () => show(true));

export { location };

export function navigate(to: string, options: { replace?: boolean } = {}) {
  if (options.replace) window.history.replaceState(null, "", to);
  else window.history.pushState(null, "", to);
  show(!options.replace);
}

/** A link that moves without a page load. A modified click (new tab) keeps the browser's own behaviour. */
export function follow(event: MouseEvent, to: string) {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)
    return;
  event.preventDefault();
  navigate(to);
}
