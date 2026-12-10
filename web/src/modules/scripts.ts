import { defineWebModule } from "./types";

export default defineWebModule({
  name: "scripts",
  feature: "scripts",
  routes: [
    {
      path: "/w/:ws/p/:p/forms/:id/scripts/:hook",
      section: "project",
      component: () => import("../pages/ScriptEditor"),
    },
    {
      path: "/w/:ws/p/:p/feeds/:id/scripts/:hook",
      section: "project",
      component: () => import("../pages/ScriptEditor"),
    },
  ],
  entitySections: [
    {
      key: "scripts.form",
      label: "Scripts",
      icon: "scripts",
      kind: "forms.form",
      component: () => import("../pages/scripts/EntityScripts"),
    },
    {
      key: "scripts.feed",
      label: "Scripts",
      icon: "scripts",
      kind: "feeds.feed",
      component: () => import("../pages/scripts/EntityScripts"),
    },
  ],
  nav: [],
});
