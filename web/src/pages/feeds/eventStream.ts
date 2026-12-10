import { createEffect, createMemo, createSignal } from "solid-js";
import { createSubmit } from "../../ui/submit";
import { type EventPage, type FeedEvent, feedsApi } from "./api";
import { follow } from "./live";

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/**
 * A feed's events, oldest first, kept current while the page is open: a long-poll loop appends what arrives.
 * The loop stops when the page goes away or the feed changes. A backlog of more than one page waits for "Load
 * more" so new events never jump ahead of the ones the person has not paged through.
 */
export function createEventStream(at: () => { ws: string; p: string; id: string }) {
  const [items, setItems] = createSignal<FeedEvent[] | undefined>(undefined);
  const [more, setMore] = createSignal(false);
  const [problem, setProblem] = createSignal<string | undefined>(undefined);
  // The loop reads these right after it writes them, and a signal write only shows after the next flush.
  const position = { after: 0, more: false };
  const take = (page: EventPage) => {
    position.after = page.next_cursor;
    position.more = page.more;
    setMore(page.more);
  };
  const reset = () => {
    position.after = 0;
    position.more = false;
    setMore(false);
    setItems(undefined);
  };

  // A memo, so a location change that keeps the feed (a ?tab= move) does not restart the stream.
  createEffect(
    createMemo(() => `${at().ws}/${at().p}/${at().id}`),
    () => {
      const { ws, p, id } = at();
      let alive = true;
      const held = new AbortController();
      reset();
      setProblem(undefined);
      void follow({
        alive: () => alive,
        paused: () => position.more,
        after: () => position.after,
        read: (after, wait) => feedsApi.events(ws, p, id, after, wait, held.signal),
        apply: (page) => {
          setItems((now) => [...(now ?? []), ...page.items]);
          take(page);
        },
        restart: reset,
        fail: setProblem,
        sleep,
        now: Date.now,
      });
      return () => {
        alive = false;
        held.abort();
      };
    },
  );

  const loadMore = createSubmit("Loading...", async () => {
    const { ws, p, id } = at();
    const page = await feedsApi.events(ws, p, id, position.after);
    setItems((now) => [...(now ?? []), ...page.items]);
    take(page);
  });

  return { items, more, problem, loadMore };
}
