import core from "./core";
import feeds from "./feeds";
import forms from "./forms";
import scripts from "./scripts";
import { type Params, type Section, fill, match } from "./match";
import type { NavItem, PaletteContext, PaletteRow, WebModule, WebRoute } from "./types";

/** Every web module, in the order their routes register. Each feature module adds one line. */
export const modules: WebModule[] = [core, scripts, forms, feeds];

export type Resolved = { module: string; route: WebRoute; params: Params };

/** The route that answers `path`, with its params. Registration order wins a tie, which the tests rule out. */
export function resolve(path: string, list: readonly WebModule[] = modules): Resolved | undefined {
  for (const module of list) {
    for (const route of module.routes) {
      const params = match(route.path, path);
      if (params) return { module: module.name, route, params };
    }
  }
  return undefined;
}

const isOn = (module: WebModule, featureOn?: (name: string) => boolean) =>
  !module.feature || !featureOn || featureOn(module.feature);

/** The nav items of one section, lowest `order` first. `featureOn` hides the items of a module that is off. */
export function navFor(
  section: Section,
  list: readonly WebModule[] = modules,
  featureOn?: (name: string) => boolean,
): NavItem[] {
  return list
    .filter((module) => isOn(module, featureOn))
    .flatMap((module) => module.nav)
    .filter((item) => item.section === section)
    .toSorted((a, b) => a.order - b.order);
}

/** A nav item's target for the given params, or undefined when the item needs a param the person hasn't got. */
export function navHref(item: NavItem, params: Partial<Params>): string | undefined {
  return fill(item.path, params);
}

/** What the palette lists: every module's own rows, plus a row for each nav item the context can reach. */
export function paletteRows(
  cx: PaletteContext,
  params: Partial<Params>,
  list: readonly WebModule[] = modules,
): PaletteRow[] {
  const rows: PaletteRow[] = [];
  for (const module of list) {
    if (!isOn(module, cx.featureOn)) continue;
    for (const item of module.nav) {
      const to = navHref(item, params);
      if (!to || (item.adminOnly && !cx.admin)) continue;
      rows.push({ id: `nav:${item.path}`, label: item.label, group: "Go to", to });
    }
    rows.push(...(module.palette?.(cx) ?? []));
  }
  return rows;
}
