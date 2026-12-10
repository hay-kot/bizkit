/** Which project groups the sidebar shows open, per workspace. A project with no entry is open only while it is the current one. */
export type TreeState = Record<string, Record<string, boolean>>;

/** Reads what `JSON.stringify(TreeState)` wrote. Anything else, or nothing, reads as empty. */
export function parseTree(text: string | null | undefined): TreeState {
  try {
    const parsed: unknown = JSON.parse(text ?? "{}");
    if (typeof parsed !== "object" || parsed === null) return {};
    const kept: TreeState = {};
    for (const [ws, groups] of Object.entries(parsed)) {
      if (typeof groups !== "object" || groups === null) continue;
      const flags: Record<string, boolean> = {};
      for (const [p, open] of Object.entries(groups)) {
        if (typeof open === "boolean") flags[p] = open;
      }
      kept[ws] = flags;
    }
    return kept;
  } catch {
    return {};
  }
}

export function isOpen(
  state: TreeState,
  ws: string,
  p: string,
  current: string | undefined,
): boolean {
  return state[ws]?.[p] ?? p === current;
}

/** `state` with one group set; the same object when nothing changes. */
export function withGroup(state: TreeState, ws: string, p: string, open: boolean): TreeState {
  if (state[ws]?.[p] === open) return state;
  return { ...state, [ws]: { ...state[ws], [p]: open } };
}
