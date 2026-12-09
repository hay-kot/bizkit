import { resolve } from "../../modules";
import { location } from "../../router";
import { here } from "../../shell/where";

/** The workspace, project and feed the URL names. */
export function feedIds(): { ws: string; p: string; id?: string } | undefined {
  const { ws, p } = here();
  if (!ws || !p) return undefined;
  const id = resolve(location().path)?.params["id"];
  return { ws, p, ...(id ? { id } : {}) };
}
