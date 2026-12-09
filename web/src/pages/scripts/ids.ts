import { location } from "../../router";
import { resolve } from "../../modules";
import { here } from "../../shell/where";

/** The workspace, project and script the URL names. */
export function scriptIds(): { ws: string; p: string; id?: string } | undefined {
  const { ws, p } = here();
  if (!ws || !p) return undefined;
  const id = resolve(location().path)?.params["id"];
  return { ws, p, ...(id ? { id } : {}) };
}
