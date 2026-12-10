import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import type { Project } from "../api";
import { modules, navFor, navHref } from "../modules";
import type { NavItem } from "../modules/types";
import { follow, location, navigate } from "../router";
import { featureOn, featuresKnown, loadFeatures, loadProjects, projectsOf } from "../session";
import { Dynamic } from "@solidjs/web";
import { AddIcon, DisclosureIcon, MoreIcon, moduleIcons, type Icon } from "../ui/icons";
import type { MenuItem } from "../ui/Menu";
import { Skeleton } from "../ui/Skeleton";
import { MenuButton } from "./MenuButton";
import { RenameProject } from "./RenameProject";
import { setGroup, tree } from "./tree";
import { isOpen } from "./treeModel";
import { here, isAdmin, targets } from "./where";

const enc = encodeURIComponent;

/** The links a person can see in one section: the feature and admin filters the palette applies too. */
function itemsOf(section: "workspace" | "project", ws: string): NavItem[] {
  const on = (name: string) => featureOn(ws, name);
  return navFor(section, modules, on).filter((item) => !item.adminOnly || isAdmin());
}

/** Marks the link of the page shown, and of a page under it such as a form's own page. */
const current = (to: string) => {
  const path = location().path;
  return path === to || path.startsWith(`${to}/`) ? "page" : undefined;
};

function SideLink(props: { to: string; label: string; icon: Icon; sub?: boolean }) {
  return (
    <a
      class={{ "side-link": true, "side-sub": !!props.sub }}
      href={props.to}
      aria-current={current(props.to)}
      onClick={(e) => follow(e, props.to)}
    >
      <Dynamic component={props.icon} aria-hidden="true" />
      <span class="side-link-text">{props.label}</span>
    </a>
  );
}

/**
 * The workspace's pages, then its projects as groups with each project's pages inside, as Linear lists a
 * workspace's teams. A project's pages show only inside its group, so no link points at an unnamed project.
 */
export function SideNav() {
  const ws = createMemo(() => targets().ws);
  const [loading, setLoading] = createSignal(false);
  createEffect(ws, (id) => {
    if (!id || featuresKnown(id)) return;
    setLoading(true);
    void loadFeatures(id)
      .catch(() => undefined)
      .finally(() => setLoading(false));
  });
  createEffect(ws, (id) => {
    if (id && projectsOf(id) === undefined) void loadProjects(id).catch(() => undefined);
  });
  // A project opened from anywhere (a link, the palette) shows its group open. Deferred: on a fresh load the
  // stored choice stands, so a group closed while its project was open stays closed.
  createEffect(
    createMemo(() => here().p),
    (p) => {
      const id = ws();
      if (id && p) setGroup(id, p, true);
    },
    { defer: true },
  );
  // While a workspace's features load, its module links are unknown; placeholders keep their room so the links
  // don't arrive in two steps. A failed load shows the links that need no feature.
  const unknown = () => loading() && !featuresKnown(ws());
  return (
    <nav class="side-nav" aria-label="Pages" aria-busy={unknown() ? "true" : undefined}>
      <Show when={ws()}>
        {(id) => (
          <Show when={!unknown()} fallback={<Skeleton lines={5} />}>
            <div class="side-block">
              <For each={itemsOf("workspace", id())}>
                {(item) => (
                  <Show when={navHref(item, { ws: id() })}>
                    {(to) => (
                      <SideLink to={to()} label={item.label} icon={moduleIcons[item.icon]} />
                    )}
                  </Show>
                )}
              </For>
            </div>
            <Projects ws={id()} />
          </Show>
        )}
      </Show>
    </nav>
  );
}

function Projects(props: { ws: string }) {
  const [renaming, setRenaming] = createSignal<Project | undefined>(undefined);
  return (
    <div role="group" aria-labelledby="side-title-projects">
      <p class="side-title" id="side-title-projects">
        Projects
      </p>
      <Show when={projectsOf(props.ws)} fallback={<Skeleton lines={3} />}>
        {(list) => (
          <>
            <For each={list()}>
              {(project) => (
                <ProjectGroup
                  ws={props.ws}
                  project={project}
                  onRename={() => setRenaming(project)}
                />
              )}
            </For>
            <Show when={list().length === 0}>
              <SideLink
                to={`/w/${enc(props.ws)}/projects?new=1`}
                label="New project"
                icon={AddIcon}
              />
            </Show>
          </>
        )}
      </Show>
      <Show when={renaming()}>
        {(project) => (
          <RenameProject
            ws={props.ws}
            project={project()}
            onDone={async () => {
              await loadProjects(props.ws);
              setRenaming(undefined);
            }}
            onCancel={() => setRenaming(undefined)}
          />
        )}
      </Show>
    </div>
  );
}

function ProjectGroup(props: { ws: string; project: Project; onRename: () => void }) {
  const open = () => isOpen(tree(), props.ws, props.project.id, here().p);
  const links = () =>
    itemsOf("project", props.ws).flatMap((item) => {
      const to = navHref(item, { ws: props.ws, p: props.project.id });
      return to ? [{ to, label: item.label, icon: moduleIcons[item.icon] }] : [];
    });
  const first = () => links()[0]?.to;
  const toggle = () => {
    const opening = !open();
    setGroup(props.ws, props.project.id, opening);
    const to = first();
    if (opening && to && here().p !== props.project.id) navigate(to);
  };
  const menu = (): MenuItem[] => [
    ...(first() ? [{ label: "Open", run: () => navigate(first() ?? "") }] : []),
    { label: "Rename project", run: props.onRename },
    "divider",
    { label: "All projects", run: () => navigate(`/w/${enc(props.ws)}/projects`) },
  ];
  const listId = () => `side-project-${props.project.id}`;
  return (
    <div class="side-group" role="group" aria-label={props.project.name}>
      <div class={{ "side-group-row": true, "is-current": here().p === props.project.id }}>
        <button
          type="button"
          class="side-group-toggle"
          aria-expanded={open() ? "true" : "false"}
          aria-controls={listId()}
          onClick={toggle}
        >
          <DisclosureIcon
            size={14}
            aria-hidden="true"
            class={open() ? "chevron side-twisty" : "chevron side-twisty is-closed"}
          />
          <span class="side-group-name">{props.project.name}</span>
        </button>
        <MenuButton
          class="quiet side-group-more"
          label={`${props.project.name} options`}
          name={`${props.project.name} options`}
          items={menu}
        >
          <MoreIcon aria-hidden="true" />
        </MenuButton>
      </div>
      <Show when={open()}>
        <div id={listId()}>
          <For each={links()}>
            {(link) => <SideLink to={link.to} label={link.label} icon={link.icon} sub />}
          </For>
        </div>
      </Show>
    </div>
  );
}
