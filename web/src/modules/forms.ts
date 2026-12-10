import { fill } from "./match";
import { defineWebModule } from "./types";
import type { PaletteRow } from "./types";

/** Rows that go straight to creating a form in the project the person is in. */
function paletteRows(cx: { ws?: string; project?: string }): PaletteRow[] {
  if (!cx.ws || !cx.project) return [];
  const to = fill("/w/:ws/p/:p/forms", { ws: cx.ws, p: cx.project });
  if (!to) return [];
  return [
    {
      id: "forms:new",
      label: "New form",
      group: "Forms",
      keywords: ["create", "add", "contact", "submissions"],
      to: `${to}?new=1`,
    },
  ];
}

export default defineWebModule({
  name: "forms",
  feature: "forms",
  routes: [
    { path: "/w/:ws/p/:p/forms", section: "project", component: () => import("../pages/Forms") },
    {
      path: "/w/:ws/p/:p/forms/:id",
      section: "project",
      component: () => import("../pages/Form"),
    },
  ],
  palette: paletteRows,
  nav: [
    { label: "Forms", icon: "forms", path: "/w/:ws/p/:p/forms", section: "project", order: 110 },
  ],
});
