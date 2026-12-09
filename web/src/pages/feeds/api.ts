import { type Input, type Output, call } from "../../api";
import type { components } from "../../api/schema";

type Schemas = components["schemas"];
export type Feed = Schemas["Feed"];
export type FeedEvent = Schemas["FeedEvent"];
export type EventPage = Output<"/api/v1/feeds/{feed_id}/events", "get">;
export type Rejection = Schemas["FeedRejection"];
export type FeedSource = Schemas["FeedSource"];
export type Verifier = Schemas["Verifier"];
export type VerifierInput = Schemas["VerifierInput"];

const FEEDS = "/api/v1/workspaces/{workspace_id}/projects/{project_id}/feeds" as const;
const FEED = `${FEEDS}/{feed_id}` as const;

/** What `feeds.update` takes: each field is optional, and `null` clears a retention limit. */
export type FeedChanges = Input<typeof FEED, "patch">["body"];

/** The feed operations. They live beside the pages so the shared api table stays one list per module. */
export const feedsApi = {
  list: (workspace_id: string, project_id: string) =>
    call("get", FEEDS, { path: { workspace_id, project_id } }),
  get: (workspace_id: string, project_id: string, feed_id: string) =>
    call("get", FEED, { path: { workspace_id, project_id, feed_id } }),
  create: (
    workspace_id: string,
    project_id: string,
    body: { name: string; verifier: VerifierInput },
  ) => call("post", FEEDS, { path: { workspace_id, project_id }, body }),
  update: (workspace_id: string, project_id: string, feed_id: string, body: FeedChanges) =>
    call("patch", FEED, { path: { workspace_id, project_id, feed_id }, body }),
  rotateKey: (workspace_id: string, project_id: string, feed_id: string) =>
    call("post", `${FEED}/rotate-key`, { path: { workspace_id, project_id, feed_id } }),
  testVerify: (
    workspace_id: string,
    project_id: string,
    feed_id: string,
    body: { headers: string[][]; body: string },
  ) => call("post", `${FEED}/test-verify`, { path: { workspace_id, project_id, feed_id }, body }),
  remove: (workspace_id: string, project_id: string, feed_id: string) =>
    call("delete", FEED, { path: { workspace_id, project_id, feed_id } }),
  /** One page after `after`. A `wait` above 0 holds the request until an event arrives or the seconds pass. */
  events: (
    workspace_id: string,
    project_id: string,
    feed_id: string,
    after: number,
    wait = 0,
    signal?: AbortSignal,
  ) =>
    call("get", `${FEED}/events`, {
      path: { workspace_id, project_id, feed_id },
      query: { after, limit: PAGE_SIZE, ...(wait > 0 ? { wait } : {}) },
      signal,
    }),
  rejections: (workspace_id: string, project_id: string, feed_id: string) =>
    call("get", `${FEED}/rejections`, { path: { workspace_id, project_id, feed_id } }),
  sources: (workspace_id: string, project_id: string, feed_id: string) =>
    call("get", `${FEED}/sources`, { path: { workspace_id, project_id, feed_id } }),
  /** The feeds of the project that mirror one source, such as a form. */
  feedsOfSource: (
    workspace_id: string,
    project_id: string,
    source_kind: string,
    source_id: string,
  ) =>
    call("get", `${FEEDS}/sources`, {
      path: { workspace_id, project_id },
      query: { source_kind, source_id },
    }),
  addSource: (
    workspace_id: string,
    project_id: string,
    feed_id: string,
    source_kind: string,
    source_id: string,
  ) =>
    call("put", `${FEED}/sources/{source_kind}/{source_id}`, {
      path: { workspace_id, project_id, feed_id, source_kind, source_id },
    }),
  removeSource: (
    workspace_id: string,
    project_id: string,
    feed_id: string,
    source_kind: string,
    source_id: string,
  ) =>
    call("delete", `${FEED}/sources/{source_kind}/{source_id}`, {
      path: { workspace_id, project_id, feed_id, source_kind, source_id },
    }),
};

export const PAGE_SIZE = 50;
