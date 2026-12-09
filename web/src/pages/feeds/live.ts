import { ApiFailure } from "../../api";
import type { EventPage } from "./api";

/** How long the server may hold a read that has nothing new, in seconds. The server's own limit is 25. */
export const WAIT_SECS = 25;
const BACKOFF_FIRST_MS = 1000;
const BACKOFF_MAX_MS = 30_000;
/** A held read that comes back empty sooner than this did not wait, so the loop pauses before asking again. */
const TOO_QUICK_MS = 500;
const PAUSED_CHECK_MS = 500;

/** The delay after a failure: 1 s, doubling to a limit of 30 s. */
export function backoff(previous: number | undefined): number {
  return previous === undefined ? BACKOFF_FIRST_MS : Math.min(previous * 2, BACKOFF_MAX_MS);
}

export type Follower = {
  /** False once the tab is gone: the loop ends after the read in flight. */
  alive: () => boolean;
  /** True while the person pages through a backlog by hand; new events wait until the last page is in. */
  paused: () => boolean;
  after: () => number;
  read: (after: number, wait: number) => Promise<EventPage>;
  apply: (page: EventPage) => void;
  /** The server pruned events the list never showed (410): start again from the oldest kept one. */
  restart: () => void;
  /** The words for a failure, or undefined once reads work again. */
  fail: (message: string | undefined) => void;
  sleep: (ms: number) => Promise<void>;
  now: () => number;
};

/**
 * Reads the first page at once, then holds a read open for new events, over and over. It backs off when a read
 * fails and stops at the next chance after `alive` turns false. The server keeps no state for the reader, so a
 * dropped read loses nothing: the next one asks from the same `after`.
 */
export async function follow(f: Follower): Promise<void> {
  let started = false;
  let delay: number | undefined;
  while (f.alive()) {
    if (started && f.paused()) {
      await f.sleep(PAUSED_CHECK_MS);
      continue;
    }
    const began = f.now();
    try {
      const wait = started ? WAIT_SECS : 0;
      const page = await f.read(f.after(), wait);
      if (!f.alive()) return;
      f.apply(page);
      started = true;
      delay = undefined;
      f.fail(undefined);
      if (wait > 0 && page.items.length === 0 && f.now() - began < TOO_QUICK_MS) {
        await f.sleep(BACKOFF_FIRST_MS);
      }
    } catch (failure) {
      if (!f.alive()) return;
      if (failure instanceof ApiFailure && failure.status === 410) {
        f.restart();
        started = false;
        continue;
      }
      delay = backoff(delay);
      f.fail(failure instanceof Error ? failure.message : String(failure));
      await f.sleep(delay);
    }
  }
}
