import { projectsOf, workspaceList } from "../session";
import { fill } from "./match";
import { defineWebModule } from "./types";
import type { PaletteRow } from "./types";

const enc = encodeURIComponent;

/** A project's first page. */
const PROJECT_HOME = "/w/:ws/p/:p/secrets";

/** Rows for the workspaces the person is in, the projects of the one they are in, and the create actions. */
function paletteRows(cx: { ws?: string; project?: string; admin: boolean }): PaletteRow[] {
  const rows: PaletteRow[] = [
    { id: "core:home", label: "Workspaces", group: "Go to", kind: "page", to: "/" },
    { id: "core:account", label: "Account", group: "Go to", kind: "page", to: "/account" },
    {
      id: "core:new-workspace",
      label: "New workspace",
      group: "Workspaces",
      keywords: ["create", "add"],
      to: "/?new=1",
    },
  ];
  for (const workspace of workspaceList() ?? []) {
    rows.push({
      id: `core.workspace:${workspace.id}`,
      label: workspace.name,
      group: "Workspaces",
      kind: "workspace",
      keywords: ["open", "switch"],
      to: `/w/${enc(workspace.id)}/projects`,
    });
  }
  if (!cx.ws) return rows;
  for (const project of projectsOf(cx.ws) ?? []) {
    const to = fill(PROJECT_HOME, { ws: cx.ws, p: project.id });
    if (!to) continue;
    rows.push({
      id: `core.project:${project.id}`,
      label: project.name,
      group: "Projects",
      kind: "project",
      keywords: ["open", "switch"],
      to,
    });
  }
  rows.push({
    id: "core:new-project",
    label: "New project",
    group: "Projects",
    keywords: ["create", "add"],
    to: `/w/${enc(cx.ws)}/projects?new=1`,
  });
  if (cx.admin) {
    rows.push({
      id: "core:new-token",
      label: "New token",
      group: "API tokens",
      keywords: ["create", "add", "api", "key"],
      to: `/w/${enc(cx.ws)}/settings?tab=tokens&new=1`,
    });
  }
  if (cx.project) {
    rows.push({
      id: "core:new-secret",
      label: "New secret",
      group: "Secrets",
      keywords: ["create", "add", "set"],
      to: `/w/${enc(cx.ws)}/p/${enc(cx.project)}/secrets?new=1`,
    });
  }
  return rows;
}

/** Core is a web module like any other: its pages and links go through the same registry. */
export default defineWebModule({
  name: "core",
  routes: [
    { path: "/", section: "top", component: () => import("../pages/Home") },
    { path: "/sign-in", section: "top", public: true, component: () => import("../pages/SignIn") },
    {
      path: "/sign-in/email",
      section: "top",
      public: true,
      component: () => import("../pages/EmailSignIn"),
    },
    { path: "/account", section: "top", component: () => import("../pages/Account") },
    {
      path: "/invite/:token",
      section: "top",
      public: true,
      component: () => import("../pages/Invite"),
    },
    { path: "/w/:ws", section: "workspace", component: () => import("../pages/WorkspaceHome") },
    { path: "/w/:ws/projects", section: "workspace", component: () => import("../pages/Projects") },
    { path: "/w/:ws/settings", section: "workspace", component: () => import("../pages/Settings") },
    {
      path: "/w/:ws/p/:p/secrets",
      section: "project",
      component: () => import("../pages/Secrets"),
    },
  ],
  palette: paletteRows,
  nav: [
    {
      label: "Secrets",
      icon: "secrets",
      path: "/w/:ws/p/:p/secrets",
      section: "project",
      order: 90,
    },
    {
      label: "Projects",
      icon: "projects",
      path: "/w/:ws/projects",
      section: "workspace",
      order: 10,
    },
    {
      label: "Settings",
      icon: "settings",
      path: "/w/:ws/settings",
      section: "workspace",
      order: 99,
      adminOnly: true,
    },
  ],
});
