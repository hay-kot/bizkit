import { flush } from "solid-js";

/** What a view transition moves; motion.css styles each one. */
export type MotionKind = "page" | "tab" | "panel" | "drawer" | "toast";

const root = document.documentElement;
const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
const viewTransitions = typeof document.startViewTransition === "function";

// The first page load never moves: motion turns on at the person's first input. Until then the duration
// tokens are 0 (tokens.css).
const arm = () => {
  root.dataset["motion"] = "";
  window.removeEventListener("pointerdown", arm, true);
  window.removeEventListener("keydown", arm, true);
};
window.addEventListener("pointerdown", arm, true);
window.addEventListener("keydown", arm, true);
if (!viewTransitions) root.classList.add("no-vt");

const moving = () => "motion" in root.dataset && !reduced.matches;

/** The longest a page change waits for the new page before it shows: longer would hold the screen. */
const PAGE_WAIT_MS = 100;

const serial: Record<string, number> = {};

/**
 * Applies `update` inside a view transition of `kind`, or at once when the browser has none, motion is
 * still off, or the person asked for reduced motion. `named` takes the transition's name while it runs:
 * for an element that a class in motion.css cannot pick out alone. `ready` says when the new state is in
 * the page; the transition waits for it, at most PAGE_WAIT_MS.
 */
export function transition(
  kind: MotionKind,
  update: () => void,
  options: { named?: HTMLElement | undefined; ready?: () => boolean } = {},
) {
  if (!viewTransitions || !moving()) {
    update();
    return;
  }
  const mine = (serial[kind] = (serial[kind] ?? 0) + 1);
  root.classList.add(`vt-${kind}`);
  if (options.named) options.named.style.viewTransitionName = kind;
  const run = document.startViewTransition(async () => {
    update();
    flush();
    if (options.ready) await until(options.ready, PAGE_WAIT_MS);
  });
  void run.finished.finally(() => {
    if (options.named) options.named.style.viewTransitionName = "";
    // A newer transition of the same kind skips this one; its class must stay until it ends.
    if (serial[kind] === mine) root.classList.remove(`vt-${kind}`);
  });
}

// A timer, not requestAnimationFrame: the browser renders no frames while a transition's update runs.
function until(done: () => boolean, ms: number) {
  const stop = performance.now() + ms;
  return new Promise<void>((resolve) => {
    const look = () => {
      if (done() || performance.now() >= stop) resolve();
      else setTimeout(look, 10);
    };
    look();
  });
}
