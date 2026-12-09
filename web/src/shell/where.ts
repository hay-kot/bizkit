import { location } from "../router";
import { resolve } from "../modules";
import type { Params } from "../modules/match";
import { last, roleIn } from "../session";

/** The workspace and project the URL names. */
export function here(): { ws?: string; p?: string } {
  const params = resolve(location().path)?.params ?? {};
  return {
    ...(params["ws"] ? { ws: params["ws"] } : {}),
    ...(params["p"] ? { p: params["p"] } : {}),
  };
}

/**
 * The params the sidebar's links and the palette fill: the URL's workspace and project, else the last ones opened.
 * A project from another workspace is never mixed in.
 */
export function targets(): Partial<Params> {
  const now = here();
  const ws = now.ws ?? last().ws;
  const p = now.p ?? (ws ? last().projects[ws] : undefined);
  return { ...(ws ? { ws } : {}), ...(p ? { p } : {}) };
}

/** Whether the person is an admin of the workspace the sidebar and palette point at. */
export const isAdmin = () => roleIn(targets().ws) === "admin";
