import { location } from "../router";
import { resolve } from "../modules";
import type { Params } from "../modules/match";
import { last } from "../session";

/** The workspace and project the URL names. */
export function here(): { ws?: string; p?: string } {
  const params = resolve(location().path)?.params ?? {};
  return {
    ...(params["ws"] ? { ws: params["ws"] } : {}),
    ...(params["p"] ? { p: params["p"] } : {}),
  };
}

/**
 * The params the bar's links and the palette fill: the URL's workspace and project, else the last ones opened.
 * A project from another workspace is never mixed in.
 */
export function targets(): Partial<Params> {
  const now = here();
  const ws = now.ws ?? last().ws;
  const p = now.p ?? (ws === last().ws ? last().p : undefined);
  return { ...(ws ? { ws } : {}), ...(p ? { p } : {}) };
}

/** Whether the person may use admin pages. Every signed-in user is one until workspace roles exist. */
export const isAdmin = () => true;
