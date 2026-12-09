import { For, Show, createEffect } from "solid-js";
import { modules, navFor, navHref } from "../modules";
import type { NavItem, Section } from "../modules/types";
import { follow, location } from "../router";
import { featureOn, loadFeatures } from "../session";
import { isAdmin, targets } from "./where";

const GROUPS: { section: Section; title: string }[] = [
  { section: "project", title: "Project" },
  { section: "workspace", title: "Workspace" },
];

/** The items a person can see in one section: the feature and admin filters the palette applies too. */
function itemsOf(section: Section): NavItem[] {
  const on = (name: string) => featureOn(targets().ws, name);
  return navFor(section, modules, on).filter((item) => !item.adminOnly || isAdmin());
}

function SideLink(props: { item: NavItem }) {
  const href = () => navHref(props.item, targets());
  return (
    <Show
      when={href()}
      fallback={
        <span
          class="side-link"
          aria-disabled="true"
          title={
            props.item.section === "project" ? "Pick a project first" : "Pick a workspace first"
          }
        >
          {props.item.label}
        </span>
      }
    >
      {(to) => (
        <a
          class="side-link"
          href={to()}
          aria-current={location().path === to() ? "page" : undefined}
          onClick={(e) => follow(e, to())}
        >
          {props.item.label}
        </a>
      )}
    </Show>
  );
}

/** The module nav in two titled groups, project pages first: the section order of the app. */
export function SideNav() {
  createEffect(
    () => targets().ws,
    (id) => {
      if (id) void loadFeatures(id).catch(() => undefined);
    },
  );
  return (
    <nav class="side-nav" aria-label="Pages">
      <For each={GROUPS}>
        {(group) => (
          <Show when={itemsOf(group.section).length > 0}>
            <div role="group" aria-labelledby={`side-title-${group.section}`}>
              <p class="side-title" id={`side-title-${group.section}`}>
                {group.title}
              </p>
              <For each={itemsOf(group.section)}>{(item) => <SideLink item={item} />}</For>
            </div>
          </Show>
        )}
      </For>
    </nav>
  );
}
