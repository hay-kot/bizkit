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
 * The params the sidebar and the palette fill: the URL's workspace, else the last one opened, and the URL's project
 * only. A project page link always names its project, so there is no fallback to the last project.
 */
export function targets(): Partial<Params> {
  const now = here();
  const ws = now.ws ?? last().ws;
  return { ...(ws ? { ws } : {}), ...(now.p ? { p: now.p } : {}) };
}

/** Whether the person is an admin of the workspace the sidebar and palette point at. */
export const isAdmin = () => roleIn(targets().ws) === "admin";
