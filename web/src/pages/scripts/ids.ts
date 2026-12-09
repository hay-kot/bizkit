import { location } from "../../router";
import { resolve } from "../../modules";
import { here } from "../../shell/where";
import { type OwnerKind, ownerKindOf } from "./model";

/** The workspace, project, owning item and hook point the editor's URL names. */
export type EditorAt = { ws: string; p: string; id: string; hook: string; kind: OwnerKind };

export function scriptIds(): EditorAt | undefined {
  const { ws, p } = here();
  const found = resolve(location().path);
  if (!ws || !p || !found) return undefined;
  const { id, hook } = found.params;
  const kind = ownerKindOf(found.route.path);
  return id && hook && kind ? { ws, p, id, hook, kind } : undefined;
}
