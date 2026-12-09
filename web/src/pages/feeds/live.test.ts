import { describe, expect, test } from "bun:test";
import { ApiFailure } from "../../api";
import type { EventPage } from "./api";
import { type Follower, backoff, follow } from "./live";

const page = (next: number, count = 0, more = false): EventPage => ({
  items: Array.from({ length: count }, () => ({}) as EventPage["items"][number]),
  next_cursor: next,
  more,
});

/** A follower on a fake clock whose reads come from `script`; it stops once the script runs out. */
function harness(script: (EventPage | Error)[], extra: Partial<Follower> = {}) {
  const log = {
    reads: [] as [number, number][],
    sleeps: [] as number[],
    errors: [] as (string | undefined)[],
    applied: 0,
    restarts: 0,
  };
  let at = 0;
  let clock = 0;
  const queue = [...script];
  const follower: Follower = {
    alive: () => queue.length > 0,
    paused: () => false,
    after: () => at,
    read: async (after, wait) => {
      log.reads.push([after, wait]);
      clock += wait > 0 ? 25_000 : 5;
      const next = queue.shift();
      if (next instanceof Error) throw next;
      return next ?? page(at);
    },
    apply: (p) => {
      at = p.next_cursor;
      log.applied += p.items.length;
    },
    restart: () => {
      at = 0;
      log.restarts += 1;
    },
    fail: (m) => log.errors.push(m),
    sleep: async (ms) => {
      log.sleeps.push(ms);
    },
    now: () => clock,
    ...extra,
  };
  return { follower, log };
}

describe("backoff", () => {
  test("doubles from one second up to thirty", () => {
    const steps = [undefined, 1000, 2000, 4000, 8000, 16000, 30000].map((d) => backoff(d));
    expect(steps).toEqual([1000, 2000, 4000, 8000, 16000, 30000, 30000]);
  });
});

describe("following a feed", () => {
  test("reads the first page at once, then holds each read for news", async () => {
    const { follower, log } = harness([page(2, 2), page(3, 1), page(3)]);
    await follow(follower);
    expect(log.reads).toEqual([
      [0, 0],
      [2, 25],
      [3, 25],
    ]);
    expect(log.applied).toBe(3);
    expect(log.sleeps).toEqual([]);
  });

  test("backs off after a failure and starts over once a read works", async () => {
    const { follower, log } = harness([new Error("down"), new Error("down"), page(1, 1), page(1)]);
    await follow(follower);
    expect(log.sleeps).toEqual([1000, 2000]);
    expect(log.errors).toEqual(["down", "down", undefined, undefined]);
  });

  test("an empty answer that came back too soon is not asked for again at once", async () => {
    let reads = 0;
    const { follower, log } = harness([], {
      alive: () => reads < 4,
      read: async (...args) => {
        reads += 1;
        log.reads.push(args);
        return page(0);
      },
    });
    await follow(follower);
    expect(log.sleeps).toEqual([1000, 1000]);
  });

  test("pauses while a backlog is paged by hand", async () => {
    let paused = true;
    const { follower, log } = harness([page(50, 50, true), page(50)], {
      paused: () => {
        const was = paused;
        paused = false;
        return was;
      },
    });
    await follow(follower);
    expect(log.sleeps).toEqual([500]);
    expect(log.reads).toEqual([
      [0, 0],
      [50, 25],
    ]);
  });

  test("starts again from the oldest kept event after a 410", async () => {
    const gone = new ApiFailure(410, "pruned", "gone");
    const { follower, log } = harness([page(5, 1), gone, page(9, 3)]);
    await follow(follower);
    expect(log.restarts).toBe(1);
    expect(log.reads.map(([, wait]) => wait)).toEqual([0, 25, 0]);
    expect(log.sleeps).toEqual([]);
  });

  test("stops when the tab goes away during a read", async () => {
    let alive = true;
    const { follower, log } = harness([page(1, 1), page(2, 1)], {
      alive: () => alive,
      read: async (after, wait) => {
        log.reads.push([after, wait]);
        alive = false;
        return page(2, 1);
      },
    });
    await follow(follower);
    expect(log.applied).toBe(0);
    expect(log.reads.length).toBe(1);
  });
});
