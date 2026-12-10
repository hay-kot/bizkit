import { createSignal } from "solid-js";
import { type TreeState, parseTree, withGroup } from "./treeModel";

const KEY = "bizkit.sidebar.groups";

function storage(): Storage | undefined {
  try {
    return window.localStorage;
  } catch {
    return undefined;
  }
}

function read(): TreeState {
  try {
    return parseTree(storage()?.getItem(KEY));
  } catch {
    return {};
  }
}

const [tree, setTree] = createSignal<TreeState>(read());

export { tree };

/** Opens or closes one project group and keeps the choice for the next visit. */
export function setGroup(ws: string, p: string, open: boolean) {
  const next = withGroup(tree(), ws, p, open);
  if (next === tree()) return;
  setTree(next);
  try {
    storage()?.setItem(KEY, JSON.stringify(next));
  } catch {
    // Storage full or blocked: the choice lasts for this page only.
  }
}
