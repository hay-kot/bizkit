import { fill } from "./match";
import { defineWebModule } from "./types";
import type { PaletteRow } from "./types";

/** Rows that go straight to creating a script in the project the person is in. */
function paletteRows(cx: { ws?: string; project?: string }): PaletteRow[] {
  if (!cx.ws || !cx.project) return [];
  const to = fill("/w/:ws/p/:p/scripts", { ws: cx.ws, p: cx.project });
  if (!to) return [];
  return [
    {
      id: "scripts:new",
      label: "New script",
      group: "Scripts",
      keywords: ["create", "add", "javascript", "hook"],
      to: `${to}?new=1`,
    },
  ];
}

export default defineWebModule({
  name: "scripts",
  feature: "scripts",
  routes: [
    {
      path: "/w/:ws/p/:p/scripts",
      section: "project",
      component: () => import("../pages/Scripts"),
    },
    {
      path: "/w/:ws/p/:p/scripts/:id",
      section: "project",
      component: () => import("../pages/Script"),
    },
  ],
  entitySections: [
    {
      key: "scripts.form",
      label: "Scripts",
      kind: "forms.form",
      component: () => import("../pages/scripts/EntityScripts"),
    },
  ],
  palette: paletteRows,
  nav: [{ label: "Scripts", path: "/w/:ws/p/:p/scripts", section: "project", order: 100 }],
});
