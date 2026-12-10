import { createSignal, onCleanup } from "solid-js";
import { toast } from "./toastStore";

/** Copies a value to the clipboard. `copied()` is true for a moment after a copy; a refused copy raises a toast. */
export function createCopy(value: () => string) {
  const [copied, setCopied] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value());
      setCopied(true);
      clearTimeout(timer);
      timer = setTimeout(() => setCopied(false), 1500);
    } catch {
      toast("Couldn't copy", { body: "Select the value and copy it by hand.", tone: "error" });
    }
  };
  return { copied, copy };
}
