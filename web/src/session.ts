import { createSignal } from "solid-js";
import { ApiFailure, type Me, api } from "./api";

/** undefined while the first GET /me is out; null when signed out. */
const [account, setAccount] = createSignal<Me | null | undefined>(undefined);

export { account, setAccount };

export async function loadAccount() {
  try {
    setAccount(await api.me());
  } catch (error) {
    // Anything but a refused session (the server down, a proxy page) still shows the sign-in page, with no
    // way in until it answers; the sign-in page cannot say more than that.
    if (!(error instanceof ApiFailure) || error.status !== 401) console.error(error);
    setAccount(null);
  }
}

/** A workspace or project as the switchers list it. */
export type Choice = { id: string; name: string };

// Placeholders until the tenancy operations land: the switchers list these and the
// workspace or project named in the URL. Replace the two functions with queries then.
const PLACEHOLDER_WORKSPACES: Choice[] = [{ id: "demo", name: "Demo workspace" }];
const PLACEHOLDER_PROJECTS: Choice[] = [{ id: "website", name: "Website" }];

export const workspaces = (): Choice[] => PLACEHOLDER_WORKSPACES;
export const projects = (_workspace: string): Choice[] => PLACEHOLDER_PROJECTS;

/** The workspace and project last opened, so the bar's links have a target away from a workspace page. */
export type Last = { ws?: string; p?: string };

const LAST_KEY = "bizkit.last";

function storage(): Storage | undefined {
  try {
    return window.localStorage;
  } catch {
    return undefined;
  }
}

function readLast(): Last {
  try {
    const parsed: unknown = JSON.parse(storage()?.getItem(LAST_KEY) ?? "{}");
    if (typeof parsed !== "object" || parsed === null) return {};
    const { ws, p } = parsed as Record<string, unknown>;
    return {
      ...(typeof ws === "string" ? { ws } : {}),
      ...(typeof p === "string" ? { p } : {}),
    };
  } catch {
    return {};
  }
}

const [last, setLast] = createSignal<Last>(readLast());

export { last };

/** Remembers the workspace and project a page named. A page naming only a workspace keeps the project if it is the same workspace. */
export function remember(ws: string | undefined, p: string | undefined) {
  if (!ws) return;
  const before = last();
  const next: Last = { ws, ...(p ? { p } : before.ws === ws && before.p ? { p: before.p } : {}) };
  if (next.ws === before.ws && next.p === before.p) return;
  setLast(next);
  storage()?.setItem(LAST_KEY, JSON.stringify(next));
}
