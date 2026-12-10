import { fill } from "./match";
import { defineWebModule } from "./types";
import type { PaletteRow } from "./types";

/** Rows that go straight to creating a feed in the project the person is in. */
function paletteRows(cx: { ws?: string; project?: string }): PaletteRow[] {
  if (!cx.ws || !cx.project) return [];
  const to = fill("/w/:ws/p/:p/feeds", { ws: cx.ws, p: cx.project });
  if (!to) return [];
  return [
    {
      id: "feeds:new",
      label: "New feed",
      group: "Feeds",
      keywords: ["create", "add", "webhook", "github", "events"],
      to: `${to}?new=1`,
    },
  ];
}

export default defineWebModule({
  name: "feeds",
  feature: "feeds",
  routes: [
    {
      path: "/w/:ws/p/:p/feeds",
      section: "project",
      component: () => import("../pages/Feeds"),
    },
    {
      path: "/w/:ws/p/:p/feeds/:id",
      section: "project",
      component: () => import("../pages/Feed"),
    },
  ],
  entitySections: [
    {
      key: "feeds.form",
      label: "Feed",
      icon: "feed",
      kind: "forms.form",
      component: () => import("../pages/feeds/FormMirror"),
    },
  ],
  palette: paletteRows,
  nav: [
    { label: "Feeds", icon: "feeds", path: "/w/:ws/p/:p/feeds", section: "project", order: 120 },
  ],
});
