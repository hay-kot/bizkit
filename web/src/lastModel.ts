/** The workspace last opened, and the project last opened in each workspace. */
export type Last = { ws?: string; projects: Record<string, string> };

export const EMPTY_LAST: Last = { projects: {} };

/** Reads what `JSON.stringify(Last)` wrote. Anything else, or nothing, reads as empty. */
export function parseLast(text: string | null | undefined): Last {
  try {
    const parsed: unknown = JSON.parse(text ?? "{}");
    if (typeof parsed !== "object" || parsed === null) return EMPTY_LAST;
    const { ws, projects } = parsed as Record<string, unknown>;
    const kept: Record<string, string> = {};
    if (typeof projects === "object" && projects !== null) {
      for (const [key, value] of Object.entries(projects)) {
        if (typeof value === "string") kept[key] = value;
      }
    }
    return { ...(typeof ws === "string" ? { ws } : {}), projects: kept };
  } catch {
    return EMPTY_LAST;
  }
}

/** `before` after opening `ws`, and `p` in it when a project is named. A page naming only a workspace keeps that workspace's project. */
export function remembered(before: Last, ws: string, p: string | undefined): Last {
  const projects = p ? { ...before.projects, [ws]: p } : before.projects;
  if (before.ws === ws && projects === before.projects) return before;
  return { ws, projects };
}

/** The project to open in `ws`: the last one used there, if it still exists, else the first. */
export function projectToOpen(
  last: Last,
  ws: string,
  known: readonly { id: string }[],
): string | undefined {
  const wanted = last.projects[ws];
  if (wanted && known.some((project) => project.id === wanted)) return wanted;
  return known[0]?.id;
}
