import { type Output, call } from "../../api";
import type { components } from "../../api/schema";

type Schemas = components["schemas"];
export type Feed = Schemas["Feed"];
export type FeedEvent = Schemas["FeedEvent"];
export type EventPage = Output<"/api/v1/feeds/{feed_id}/events", "get">;
export type Verifier = Schemas["Verifier"];
export type VerifierInput = Schemas["VerifierInput"];

const FEEDS = "/api/v1/workspaces/{workspace_id}/projects/{project_id}/feeds" as const;
const FEED = `${FEEDS}/{feed_id}` as const;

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
  update: (
    workspace_id: string,
    project_id: string,
    feed_id: string,
    body: { name?: string; enabled?: boolean },
  ) => call("patch", FEED, { path: { workspace_id, project_id, feed_id }, body }),
  remove: (workspace_id: string, project_id: string, feed_id: string) =>
    call("delete", FEED, { path: { workspace_id, project_id, feed_id } }),
  events: (workspace_id: string, project_id: string, feed_id: string, after: number) =>
    call("get", `${FEED}/events`, {
      path: { workspace_id, project_id, feed_id },
      query: { after, limit: PAGE_SIZE },
    }),
};

export const PAGE_SIZE = 50;
