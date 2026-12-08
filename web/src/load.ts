import { createEffect, createSignal } from "solid-js";

export type Load<T> = {
  /** undefined until the first answer for the current key. */
  data: () => T | undefined;
  /** The words for the last failure; cleared when a load starts. */
  error: () => string | undefined;
  /** Reads again, keeping the old data on screen until the new answer comes. */
  reload: () => void;
};

/**
 * Loads `fetcher(key())` whenever the key changes, and again on `reload()`. A key of undefined loads nothing.
 * A change of key clears the data, so a page never shows one workspace's rows under another's name; a
 * reload keeps it. An answer for an old key is dropped.
 */
export function createLoad<K, T>(
  key: () => K | undefined,
  fetcher: (key: K) => Promise<T>,
): Load<T> {
  const [data, setData] = createSignal<T | undefined>(undefined);
  const [error, setError] = createSignal<string | undefined>(undefined);
  const [tick, setTick] = createSignal(0);
  let seen: K | undefined;
  let run = 0;

  createEffect(
    () => [key(), tick()] as const,
    ([k]) => {
      if (k === undefined) return;
      if (k !== seen) {
        seen = k;
        setData(undefined);
      }
      setError(undefined);
      const mine = ++run;
      fetcher(k).then(
        (value) => {
          if (mine === run) setData(() => value);
        },
        (failure: unknown) => {
          if (mine === run) setError(failure instanceof Error ? failure.message : String(failure));
        },
      );
    },
  );

  return { data, error, reload: () => setTick((n) => n + 1) };
}
