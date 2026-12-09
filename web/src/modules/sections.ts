import { modules } from "./index";
import type { EntitySection, WebModule } from "./types";

/**
 * The sections other modules add to the page of an entity of `kind`. A module that is off in the workspace
 * adds none, and an admin-only section waits for an admin.
 */
export function sectionsFor(
  kind: string,
  cx: { featureOn: (name: string) => boolean; admin: boolean },
  list: readonly WebModule[] = modules,
): EntitySection[] {
  return list
    .filter((module) => !module.feature || cx.featureOn(module.feature))
    .flatMap((module) => module.entitySections ?? [])
    .filter((section) => section.kind === kind && (!section.adminOnly || cx.admin));
}
