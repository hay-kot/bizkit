import { createSignal } from "solid-js";
import {
  ApiFailure,
  type Feature,
  type Me,
  type MyWorkspace,
  type Project,
  type Role,
  api,
} from "./api";
import { keepUnchanged } from "./keep";
import { type Last, parseLast, remembered } from "./lastModel";

/** undefined while the first GET /me is out; null when signed out. */
const [account, setAccount] = createSignal<Me | null | undefined>(undefined);

export { account, setAccount };

/** undefined until the first answer. */
const [workspaceList, setWorkspaceList] = createSignal<MyWorkspace[] | undefined>(undefined);

export { workspaceList };

export async function loadWorkspaces() {
  const { items } = await api.workspaces();
  setWorkspaceList(items);
}

/**
 * Loads the person, their workspaces and, for `ws`, the projects and features the sidebar shows, all at once: the
 * first page then already knows their roles and the shell appears whole. A failure of the workspace's own lists
 * leaves them to the sidebar's next try.
 */
export async function loadAccount(ws?: string) {
  try {
    const [me] = await Promise.all([
      api.me(),
      loadWorkspaces(),
      ws ? loadProjects(ws).catch(() => undefined) : undefined,
      ws ? loadFeatures(ws).catch(() => undefined) : undefined,
    ]);
    setAccount(me);
  } catch (error) {
    // Anything but a refused session (the server down, a proxy page) still shows the sign-in page, with no
    // way in until it answers; the sign-in page cannot say more than that.
    if (!(error instanceof ApiFailure) || error.status !== 401) console.error(error);
    setAccount(null);
  }
}

/** The caller's role in a workspace; undefined for a workspace they are not in, or before the list loads. */
export function roleIn(ws: string | undefined): Role | undefined {
  return workspaceList()?.find((w) => w.id === ws)?.role;
}

export const workspaceName = (ws: string | undefined) =>
  workspaceList()?.find((w) => w.id === ws)?.name;

const [projectMap, setProjectMap] = createSignal<Record<string, Project[]>>({});

/** The projects of a workspace the app has loaded; undefined until the first load. */
export const projectsOf = (ws: string): Project[] | undefined => projectMap()[ws];

/** Loads a workspace's projects for the switcher and the palette. Pages call it again after a change. */
export async function loadProjects(ws: string): Promise<Project[]> {
  const { items } = await api.projects(ws);
  const kept = keepUnchanged(projectMap()[ws], items);
  setProjectMap((all) => ({ ...all, [ws]: kept }));
  return kept;
}

export function forgetWorkspace(ws: string) {
  setProjectMap(({ [ws]: _gone, ...rest }) => rest);
}

const [featureMap, setFeatureMap] = createSignal<Record<string, Feature[]>>({});

/**
 * Whether a module is on in a workspace. Unknown (before the list loads, or without a workspace) counts as off,
 * so the sidebar never shows a link that then goes away.
 */
export const featureOn = (ws: string | undefined, name: string): boolean =>
  !!ws && !!featureMap()[ws]?.some((feature) => feature.name === name && feature.enabled);

/** Whether the features of a workspace have loaded. */
export const featuresKnown = (ws: string | undefined): boolean =>
  !!ws && featureMap()[ws] !== undefined;

/** Loads a workspace's features for the sidebar, the palette and the module pages. Settings calls it after a switch. */
export async function loadFeatures(ws: string): Promise<void> {
  const { items } = await api.features(ws);
  setFeatureMap((all) => ({ ...all, [ws]: items }));
}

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
    return parseLast(storage()?.getItem(LAST_KEY));
  } catch {
    return parseLast(null);
  }
}

const [last, setLast] = createSignal<Last>(readLast());

export { last };

/** Remembers the workspace and project a page named. */
export function remember(ws: string | undefined, p: string | undefined) {
  if (!ws) return;
  const before = last();
  const next = remembered(before, ws, p);
  if (next === before) return;
  setLast(next);
  try {
    storage()?.setItem(LAST_KEY, JSON.stringify(next));
  } catch {
    // Storage full or blocked: the next page load forgets, nothing else.
  }
}

/** Ends the session on the server, then shows the sign-in page. Throws the server's words on failure. */
export async function signOut() {
  await api.signOut();
  setAccount(null);
  setWorkspaceList(undefined);
}
