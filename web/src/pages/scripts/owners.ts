import { type HookInfo, type ScriptSummary, api } from "../../api";

/** An item that can own scripts. */
export type Owner = { id: string; label: string };

/**
 * The items of a kind in the project. The `test.thing` kind of test builds has one: the project.
 * Stopgap until the scripts tab of each form and feed is the only place scripts are made.
 */
export async function ownersOf(ws: string, p: string, kind: string): Promise<Owner[]> {
  if (kind === "forms.form") {
    return (await api.forms(ws, p)).items.map((form) => ({ id: form.id, label: form.name }));
  }
  if (kind === "feeds.feed") {
    return (await api.feeds(ws, p)).items.map((feed) => ({ id: feed.id, label: feed.name }));
  }
  return [{ id: p, label: "This project" }];
}

export type OwnedScript = { script: ScriptSummary; owner: string };

/** Every script of the project, found by asking each owner: the API has no project-wide list. */
export async function projectScripts(
  ws: string,
  p: string,
  hooks: HookInfo[],
): Promise<OwnedScript[]> {
  const kinds = [...new Set(hooks.map((h) => h.target.id))];
  const found = await Promise.all(
    kinds.map(async (kind) => {
      const owners = await ownersOf(ws, p, kind);
      const lists = await Promise.all(
        owners.map(async (owner) => {
          const list = await api.scripts(ws, p, kind, owner.id);
          return list.items.map((script) => ({ script, owner: owner.label }));
        }),
      );
      return lists.flat();
    }),
  );
  return found.flat();
}
