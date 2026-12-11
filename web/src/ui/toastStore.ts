import { createSignal } from "solid-js";
import { transition } from "./motion";

export type Tone = "info" | "ok" | "error";

export type ToastItem = { id: number; title: string; body?: string; tone: Tone };

const [items, setItems] = createSignal<ToastItem[]>([]);

export { items as toasts };

/** How long a toast stays: an error is read slower than a confirmation. */
export const lifetime = (tone: Tone) => (tone === "error" ? 10_000 : 5_000);

let next = 1;

/** Removes a toast; it fades out where motion is on. */
export function dismiss(id: number) {
  if (!items().some((item) => item.id === id)) return;
  transition("toast", () => setItems((all) => all.filter((item) => item.id !== id)), {
    named: document.querySelector<HTMLElement>(`[data-toast="${id}"]`) ?? undefined,
  });
}

/**
 * Raises a toast. A failed action raises one, titled in words ("Couldn't save"), never with an operation
 * name; the error is the body.
 */
export function toast(title: string, options: { body?: string; tone?: Tone } = {}): number {
  const tone = options.tone ?? "info";
  const id = next++;
  setItems((all) => [...all, { id, title, tone, ...(options.body ? { body: options.body } : {}) }]);
  setTimeout(() => dismiss(id), lifetime(tone));
  return id;
}
