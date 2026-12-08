import { defineWebModule } from "./types";

/** Core is a web module like any other: its pages and links go through the same registry. */
export default defineWebModule({
  name: "core",
  routes: [
    { path: "/", section: "top", component: () => import("../pages/Home") },
    { path: "/sign-in", section: "top", public: true, component: () => import("../pages/SignIn") },
    { path: "/account", section: "top", component: () => import("../pages/Account") },
    {
      path: "/invite/:token",
      section: "top",
      public: true,
      component: () => import("../pages/Invite"),
    },
    { path: "/w/:ws/projects", section: "workspace", component: () => import("../pages/Projects") },
    { path: "/w/:ws/settings", section: "workspace", component: () => import("../pages/Settings") },
    {
      path: "/w/:ws/p/:p/secrets",
      section: "project",
      component: () => import("../pages/Secrets"),
    },
  ],
  palette: () => [
    { id: "core:home", label: "Workspaces", group: "Go to", kind: "page", to: "/" },
    { id: "core:account", label: "Account", group: "Go to", kind: "page", to: "/account" },
  ],
  nav: [
    { label: "Secrets", path: "/w/:ws/p/:p/secrets", section: "project", order: 90 },
    { label: "Projects", path: "/w/:ws/projects", section: "workspace", order: 10 },
    {
      label: "Settings",
      path: "/w/:ws/settings",
      section: "workspace",
      order: 99,
      adminOnly: true,
    },
  ],
});
