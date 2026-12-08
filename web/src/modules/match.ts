/** Path patterns such as `/w/:ws/p/:p/forms/:id`, without a DOM. */

export type Params = Record<string, string>;

/** Where a route mounts: under a project, under a workspace, or at the top. */
export type Section = "project" | "workspace" | "top";

const parts = (path: string) => path.split("/").filter(Boolean);

function decoded(part: string): string | undefined {
  try {
    return decodeURIComponent(part);
  } catch {
    return undefined;
  }
}

/** The params of `path` under `pattern`, or undefined when it doesn't fit. A trailing slash is ignored. */
export function match(pattern: string, path: string): Params | undefined {
  const want = parts(pattern);
  const have = parts(path);
  if (want.length !== have.length) return undefined;
  const params: Params = {};
  for (const [i, part] of want.entries()) {
    const actual = have[i]!;
    if (part.startsWith(":")) {
      const value = decoded(actual);
      if (!value) return undefined;
      params[part.slice(1)] = value;
    } else if (part !== actual) {
      return undefined;
    }
  }
  return params;
}

/** The path of `pattern` with its params filled in, or undefined when one is missing. */
export function fill(pattern: string, params: Partial<Params>): string | undefined {
  const out: string[] = [];
  for (const part of parts(pattern)) {
    if (!part.startsWith(":")) {
      out.push(part);
      continue;
    }
    const value = params[part.slice(1)];
    if (!value) return undefined;
    out.push(encodeURIComponent(value));
  }
  return `/${out.join("/")}`;
}

/** The pattern with its param names erased: two patterns with one shape answer the same paths. */
export function shape(pattern: string): string {
  return `/${parts(pattern)
    .map((part) => (part.startsWith(":") ? ":" : part))
    .join("/")}`;
}

/** The section a pattern belongs to, by its prefix. */
export function sectionOf(pattern: string): Section {
  const [w, ws, p, project] = parts(pattern);
  if (w !== "w" || !ws?.startsWith(":")) return "top";
  return p === "p" && project?.startsWith(":") ? "project" : "workspace";
}
